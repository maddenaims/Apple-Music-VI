"""One-time local MusicKit authorization. Python 3, no external packages."""
from getpass import getpass
from http.server import HTTPServer, BaseHTTPRequestHandler
from pathlib import Path
import os, re, secrets, time, webbrowser

def main():
    folder = Path(os.environ["LOCALAPPDATA"]) / "AppleMusicVI"
    folder.mkdir(exist_ok=True)
    dev = getpass("Apple Music developer JWT (hidden, never paste a private key): ").strip()
    if not re.fullmatch(r"[\w-]+\.[\w-]+\.[\w-]+", dev, re.ASCII):
        raise SystemExit("Expected a signed developer token.")
    region = input("Storefront country code [us]: ").strip().lower() or "us"
    if not re.fullmatch("[a-z]{2}", region):
        raise SystemExit("Expected two letters.")
    (folder / "developer.txt").write_text(dev, encoding="ascii")
    (folder / "storefront.txt").write_text(region, encoding="ascii")
    print("Catalog configured. Tokens are stored locally as plain text in", folder)
    if input("Authorize your library with MusicKit? [y/N] ").lower() != "y":
        return
    path = "/" + secrets.token_urlsafe(32)
    done = False
    class Auth(BaseHTTPRequestHandler):
        def log_message(self, *args): pass
        def setup(self):
            super().setup()
            self.connection.settimeout(5)
        def valid(self):
            return self.path == path and self.headers.get("Host") == host
        def do_GET(self):
            if not self.valid():
                return self.send_error(404)
            self.send_response(200)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("X-Frame-Options","DENY")
            self.send_header("Content-Type","text/html; charset=utf-8")
            self.end_headers()
            self.wfile.write(page.replace("TOKEN_HERE",dev).encode())
        def do_POST(self):
            nonlocal done
            if not self.valid() or self.headers.get("Origin") != "http://" + host:
                return self.send_error(403)
            n = self.headers.get("Content-Length","")
            if not n.isdecimal() or not 1 <= int(n) <= 16384:
                return self.send_error(400)
            token = self.rfile.read(int(n))
            if not re.fullmatch(rb"[!-~]+",token) or token in (b"undefined",b"null"):
                return self.send_error(400)
            (folder / "user.txt").write_bytes(token)
            self.send_response(204)
            self.end_headers()
            done=True
    with HTTPServer(("127.0.0.1",0),Auth) as server:
        host = "127.0.0.1:" + str(server.server_port)
        server.timeout = 1
        webbrowser.open("http://" + host + path)
        deadline = time.monotonic()+300
        while not done and time.monotonic()<deadline:
            server.handle_request()
        print("Library token saved." if done else "Timed out. Check Apple authorization and your developer token.")

page = """<!doctype html><title>Apple Music VI</title>
<style>body{background:#151417;color:white;font:18px system-ui;max-width:32em;margin:12vh auto}button{background:#fa3056;color:white;padding:1em 2em;border:none;border-radius:14px;font:inherit}</style>
<h1>Apple Music VI</h1><p>Authorize library browsing with Apple. The mod saves your Music User Token on this PC.</p>
<button disabled>Connect Apple Music</button><p id="msg">Loading MusicKit…</p>
<script>
const btn=document.querySelector('button'), msg=document.querySelector('#msg');
document.addEventListener('musickitloaded',async()=>{
try {
await MusicKit.configure({developerToken:'TOKEN_HERE',app:{name:'Apple Music VI',build:'1.0'}});
btn.disabled=false;msg.textContent='';
btn.onclick=async()=>{
try{
const token=await MusicKit.getInstance().authorize();
if(!token || !(await fetch(location.pathname,{method:'POST',body:token})).ok)throw Error();
btn.disabled=true;msg.textContent='Connected. You can close this tab.';
}catch{msg.textContent='Authorization failed. Check pop-ups and your Apple Music subscription.'}
};
}catch{msg.textContent='MusicKit setup failed. Check your developer token.'}
});
</script><script src="https://js-cdn.music.apple.com/musickit/v3/musickit.js"></script>"""
if __name__ == "__main__":
    main()
