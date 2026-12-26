// Runs only as a child with an inherited control pipe. Never opens a microphone.
#include <windows.h>
#include <mmdeviceapi.h>
#include <audioclient.h>
#include <endpointvolume.h>
#include <wrl.h>
#include <atomic>
#include <thread>
using namespace Microsoft::WRL;
class Completion final : public RuntimeClass<RuntimeClassFlags<ClassicCom>, IActivateAudioInterfaceCompletionHandler, FtmBase> {
public:
    HANDLE done=CreateEventW(nullptr,TRUE,FALSE,nullptr);
    ComPtr<IAudioClient> client;
    ~Completion(){CloseHandle(done);}
    STDMETHOD(ActivateCompleted)(IActivateAudioInterfaceAsyncOperation* op) override {
        ComPtr<IUnknown> obj;
        HRESULT status=E_FAIL;
        if(SUCCEEDED(op->GetActivateResult(&status,&obj)) && SUCCEEDED(status) && obj) obj.As(&client);
        SetEvent(done);
        return S_OK;
    }
};
static bool sendBytes(const void* data,DWORD bytes){
    DWORD written=0;
    return WriteFile(GetStdHandle(STD_OUTPUT_HANDLE),data,bytes,&written,nullptr) && written==bytes;
}
extern "C" bool box_mute() {
    HRESULT init=CoInitializeEx(nullptr,COINIT_MULTITHREADED);
    if(FAILED(init)&&init!=RPC_E_CHANGED_MODE)return false;
    bool ok=false;
    {
        ComPtr<IMMDeviceEnumerator> devices;
        ComPtr<IMMDevice> speaker;
        ComPtr<IAudioEndpointVolume> volume;
        ok=SUCCEEDED(CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_ALL,IID_PPV_ARGS(&devices))) &&
           SUCCEEDED(devices->GetDefaultAudioEndpoint(eRender,eConsole,&speaker)) &&
           SUCCEEDED(speaker->Activate(__uuidof(IAudioEndpointVolume),CLSCTX_ALL,nullptr,(void**)volume.GetAddressOf())) &&
           SUCCEEDED(volume->SetMute(TRUE,nullptr));
    }
    if(SUCCEEDED(init))CoUninitialize();
    return ok;
}
static std::atomic<ULONGLONG> lease;
static bool live(){return GetTickCount64()<lease.load();}
static void reader(){
    char b;DWORD n;
    while(ReadFile(GetStdHandle(STD_INPUT_HANDLE),&b,1,&n,nullptr)&&n==1&&b=='.')
        lease=GetTickCount64()+2200;
    lease=0;
}
// ABI of AUDIOCLIENT_ACTIVATION_PARAMS (process loopback, exclude this process tree).
struct LoopParams { DWORD type,pid,mode; };
static int run(){
    auto cb=Make<Completion>();
    LoopParams params={1,GetCurrentProcessId(),1};
    PROPVARIANT arg={};
    arg.vt=VT_BLOB;
    arg.blob={sizeof(params),reinterpret_cast<BYTE*>(&params)};
    ComPtr<IActivateAudioInterfaceAsyncOperation> op;
    if(!cb||FAILED(ActivateAudioInterfaceAsync(L"VAD\\Process_Loopback",__uuidof(IAudioClient),&arg,cb.Get(),&op))||
        WaitForSingleObject(cb->done,3500)!=WAIT_OBJECT_0||!cb->client)return 2;
    auto client=cb->client;
    WAVEFORMATEX fmt={WAVE_FORMAT_PCM,2,48000,192000,4,16,0};
    ComPtr<IAudioCaptureClient> capture;
    if(FAILED(client->Initialize(AUDCLNT_SHAREMODE_SHARED,AUDCLNT_STREAMFLAGS_LOOPBACK|AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,200000,0,&fmt,nullptr))||
        FAILED(client->GetService(IID_PPV_ARGS(&capture))))return 3;
    ComPtr<IMMDeviceEnumerator> devices;
    ComPtr<IMMDevice> speaker;
    ComPtr<IAudioEndpointVolume> volume;
    BOOL muted=FALSE;
    if(FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator),nullptr,CLSCTX_ALL,IID_PPV_ARGS(&devices)))||
        FAILED(devices->GetDefaultAudioEndpoint(eRender,eConsole,&speaker))||
        FAILED(speaker->Activate(__uuidof(IAudioEndpointVolume),CLSCTX_ALL,nullptr,(void**)volume.GetAddressOf()))||
        FAILED(volume->GetMute(&muted))||FAILED(client->Start()))return 4;
    // If the output pipe blocks during a parent crash the independent watchdog still restores mute.
    std::atomic<bool> stop=false, armed=false;
    std::thread watchdog([&]{
        CoInitializeEx(nullptr,COINIT_MULTITHREADED);
        while(!armed&&!stop) Sleep(5);
        while(live()&&!stop) Sleep(30);
        if(armed&&!muted) for(int i=0;i<3&&FAILED(volume->SetMute(FALSE,nullptr));i++) Sleep(50);
        CoUninitialize();
    });
    int code=0;
    if(!live()||FAILED(volume->SetMute(TRUE,nullptr))){code=5;}
    else {
        armed=true;
        static const BYTE silence[19200]={};
        ULONGLONG check=0;
        while(live()){
            if(check<=GetTickCount64()){
                BOOL current=FALSE;
                if(FAILED(volume->GetMute(&current))||!current)break;
                check=GetTickCount64()+350;
            }
            BYTE* buf=nullptr;UINT32 frames=0;DWORD flags=0;
            HRESULT hr=capture->GetBuffer(&buf,&frames,&flags,nullptr,nullptr);
            if(hr==AUDCLNT_S_BUFFER_EMPTY){Sleep(5);continue;}
            if(FAILED(hr))break;
            bool ok=frames<=4800&&sendBytes((flags&AUDCLNT_BUFFERFLAGS_SILENT)?silence:buf,frames*4);
            capture->ReleaseBuffer(frames);
            if(!ok)break;
        }
    }
    stop=true;
    watchdog.join();
    client->Stop();
    return code;
}
extern "C" int box_audio(){
    DWORD n;char b;
    if(GetFileType(GetStdHandle(STD_INPUT_HANDLE))!=FILE_TYPE_PIPE ||
       !ReadFile(GetStdHandle(STD_INPUT_HANDLE),&b,1,&n,nullptr)||n!=1||b!='A')return 1;
    if(FAILED(CoInitializeEx(nullptr,COINIT_MULTITHREADED)))return 1;
    lease=GetTickCount64()+2200;
    std::thread(reader).detach();
    int rc=run();
    CoUninitialize();
    return rc;
}
