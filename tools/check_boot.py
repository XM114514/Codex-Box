"""Exercise both pre-login discovery versions and TLS admission with a disposable key and a local interface.
Does not install or launch a scheduled task, change firewall settings, or read the user's pairing.
"""
import hashlib
import hmac
import ipaddress
import os
from pathlib import Path
import socket
import ssl
import subprocess
import sys
import tempfile
import time


def sign(key, data):
    return hmac.digest(key, data, hashlib.sha256)


def verify(exe,v):
    # The service intentionally ignores loopback and public interfaces.
    ips = {addr[4][0] for addr in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET)
           if ipaddress.ip_address(addr[4][0]).is_private and not ipaddress.ip_address(addr[4][0]).is_loopback}
    assert ips, 'No suitable private interface'
    with tempfile.TemporaryDirectory(dir=Path('.work').resolve()) as base:
        key = sign(os.urandom(32).hex().encode('ascii'), f'CodexBox/boot/v{v}'.encode())
        path = Path(base, f'boot-v{v}.key')
        path.write_bytes(key)
        p = subprocess.Popen([str(exe.resolve()), '--boot-link', str(path)], cwd=base)
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
                client.settimeout(.3)
                challenge = os.urandom(16)
                for _ in range(16):
                    assert p.poll() is None, 'Test process exited before handshake'
                    request = bytes([v*2-1]) + challenge
                    response = bytes([v*2]) + challenge
                    for ip in ips:
                        client.sendto(request + sign(key, request), (ip, 48523))
                    try:
                        packet, addr = client.recvfrom(100)
                    except (TimeoutError,ConnectionResetError):
                        # Windows may report ICMP port unreachable during process startup.
                        time.sleep(.15)
                        continue
                    assert addr[0] in ips and addr[1] == 48523
                    if v==2:
                        assert len(packet)==81
                        pin=packet[17:49]
                        response+=pin
                    assert packet == response + sign(key, response)
                    break
                else:
                    raise AssertionError('No authenticated response on local adapter')
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as bad:
                    bad.settimeout(.5)
                    bad.sendto(request + bytes(32), addr)
                    bad.sendto(packet, addr)
                    bad.sendto(b'control', addr)
                    try:
                        bad.recv(100)
                        raise AssertionError('Unexpected reply to invalid request')
                    except TimeoutError:
                        pass
                if v==2:
                    ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
                    ctx.check_hostname=False
                    ctx.verify_mode=ssl.CERT_NONE  # check the authenticated ephemeral pin below
                    def start():
                        conn=ctx.wrap_socket(socket.create_connection((addr[0],48524),3),server_hostname="console.invalid")
                        assert hashlib.sha256(conn.getpeercert(binary_form=True)).digest()==pin
                        nonce=conn.recv(32)
                        assert len(nonce)==32
                        return conn,nonce
                    unauthorized,first=start()
                    with unauthorized:
                        unauthorized.sendall(bytes(32))
                        try: assert not unauthorized.recv(1)
                        except ConnectionResetError: pass
                    pending,second=start()
                    assert second!=first
                # The normal tray updates this timestamp as soon as its user signs in.
                stamp = time.time() + 3
                os.utime(path, (stamp, stamp))
                assert p.wait(timeout=6) == 0
                if v==2:
                    with pending:
                        try: assert not pending.recv(1)
                        except ConnectionResetError: pass
                print(f'Temporary pre-login v{v} process: verified handshake, wrong key, direction, command rejection, handoff')
        finally:
            if p.poll() is None:
                p.terminate()
                p.wait(timeout=5)


if __name__ == '__main__':
    for v in (1,2): verify(Path(sys.argv[1]),v)
