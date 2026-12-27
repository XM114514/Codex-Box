"""Create release archives from an explicit allowlist. Signing keys always stay local."""
from pathlib import Path
from zipfile import ZipFile, ZIP_DEFLATED
from hashlib import sha256
import shutil
base=Path(__file__).resolve().parents[1]
out=base/'release'/'0.10.0'
out.mkdir(parents=True,exist_ok=True)
shutil.copyfile(base/'THIRD-PARTY.txt',out/'THIRD-PARTY.txt')
shutil.copyfile(base/'README.md',out/'README.md')
def archive(name,files,parent):
    dest=out/name
    with ZipFile(dest,'w',ZIP_DEFLATED,compresslevel=9) as z:
        for p in sorted(files):
            if p.is_symlink() or p.resolve().parent!=p.absolute().parent:raise ValueError(p)
            z.write(p,p.relative_to(parent).as_posix())
    with ZipFile(dest) as z:
        assert z.testzip() is None
        print(dest.name,len(z.namelist()),'entries',dest.stat().st_size,'bytes')
    return dest
source=[base/p for p in ['.gitignore','Cargo.toml','Cargo.lock','build.rs','build.ps1','README.md','THIRD-PARTY.txt','index.html','tauri.conf.json','tsconfig.json','vite.config.js','package.json','package-lock.json']]
source.extend(base/p for p in ['.gitattributes','AGENTS.md','md/项目概述.md','.github/workflows/release.yml','.github/workflows/mobile-smoke.yml'])
for folder,ext in [('src',['.rs','.cpp']),('icons',['.png','.ico','.rgba']),('android',['.kt','.java','.py','.js','.css','.html','.mjs']),('tools',['.py','.ps1','.java']),('ui',['.css','.tsx','.ts'])]:
    source.extend(p for p in (base/folder).rglob('*') if p.suffix in ext and p.is_file())
s=archive('CodexBox-0.10.0-source.zip',source,base)
files=[out/'CodexBox.exe',out/'CodexBox-1.18.0.apk',out/'README.md',out/'THIRD-PARTY.txt']
assert files[0].read_bytes()==(base/'target/release/CodexBox.exe').read_bytes()
b=archive('CodexBox-0.10.0.zip',files,out)
(out/'SHA256SUMS.txt').write_text(''.join(sha256(p.read_bytes()).hexdigest()+'  '+p.name+'\n' for p in files+[b,s]),encoding='utf-8')
