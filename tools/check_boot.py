"""Exercise only the pre-login status protocol with a disposable key and a local interface.
Does not install or launch a scheduled task, change firewall settings, or read the user's pairing.
"""
import hashlib
import hmac
import ipaddress
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import time


def sign(key, data):
    return hmac.digest(key, data, hashlib.sha256)


def verify(exe):
    # The service intentionally ignores loopback and public interfaces.
    ips = {addr[4][0] for addr in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET)
           if ipaddress.ip_address(addr[4][0]).is_private and not ipaddress.ip_address(addr[4][0]).is_loopback}
    assert ips, 'No suitable private interface'
    with tempfile.TemporaryDirectory(dir=Path('.work').resolve()) as base:
        key = sign(os.urandom(32).hex().encode('ascii'), b'CodexBox/boot/v1')
        path = Path(base, 'boot-v1.key')
        path.write_bytes(key)
        p = subprocess.Popen([str(exe.resolve()), '--boot-link', str(path)], cwd=base)
        try:
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
                client.settimeout(.3)
                challenge = os.urandom(16)
                for _ in range(16):
                    assert p.poll() is None, 'Test process exited before handshake'
                    request = bytes([1]) + challenge
                    response = bytes([2]) + challenge
                    for ip in ips:
                        client.sendto(request + sign(key, request), (ip, 48523))
                    try:
                        packet, addr = client.recvfrom(100)
                    except (TimeoutError,ConnectionResetError):
                        # Windows may report ICMP port unreachable during process startup.
                        time.sleep(.15)
                        continue
                    assert addr[0] in ips and addr[1] == 48523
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
                # The normal tray updates this timestamp as soon as its user signs in.
                stamp = time.time() + 3
                os.utime(path, (stamp, stamp))
                assert p.wait(timeout=6) == 0
                print('Temporary pre-login process: verified handshake, wrong key, direction, command rejection, handoff')
        finally:
            if p.poll() is None:
                p.terminate()
                p.wait(timeout=5)


if __name__ == '__main__':
    verify(Path(sys.argv[1]))
