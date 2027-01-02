import json,re,io,struct,zlib,sys
from http.server import *
from urllib.parse import urlparse,parse_qs
def png(n,w=300,h=450):
    row=b'\0'+bytes([(n*37)%256,(n*91)%256,120])*w
    c=lambda t,d: struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
    return b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>IIBBBBB',w,h,8,2,0,0,0))+c(b'IDAT',zlib.compress(row*h))+c(b'IEND',b'')
def y4m():
    b=b"YUV4MPEG2 W320 H180 F10:1 Ip A1:1 C420jpeg\n"
    for i in range(1200): b+=b"FRAME\n"+bytes([20+i%200])*(320*180)+b'\x80'*(320*90)
    return b
VID=y4m()
def item(i,resume=False):
    v={"Id":f"m{i}","Name":f"Film {i}","Type":"Movie","ProductionYear":2000+i%25,"RunTimeTicks":1200000000,"Overview":"Sample "*30,"ImageTags":{"Primary":"t"},"BackdropImageTags":["b"],"UserData":{"PlaybackPositionTicks":300000000 if resume else 0,"Played":False}}
    return v
class H(BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def log_message(s,*a): pass
    def go(s):
        n=int(s.headers.get('content-length') or 0); body=s.rfile.read(n)
        u=urlparse(s.path); q=parse_qs(u.query); p=u.path; print(s.command,p,body[:160] if 'Playing' in p else '',flush=True)
        mime='application/json'; code=200; extra={}
        if p=='/Users/AuthenticateByName': d={"User":{"Id":"usr"},"AccessToken":"dummy"}
        elif p=='/Items': d={"Items":[item(i) for i in range(int(q.get('Limit',['60'])[0]))],"TotalRecordCount":600}
        elif p=='/UserItems/Resume': d={"Items":[item(0,True)],"TotalRecordCount":1}
        elif p.endswith('/PlaybackInfo'): d={"PlaySessionId":"s","MediaSources":[{"Id":"file","SupportsDirectPlay":True}]}
        elif '/Images/' in p:
            mime='image/png'; d=png(int(re.findall(r'\d+',p)[0]) if re.findall(r'\d+',p) else 1)
        elif p.startswith('/Videos/') and p.endswith('stream'):
            mime='video/x-yuv4mpeg'; d=VID; r=s.headers.get('Range'); extra={'Accept-Ranges':'bytes'}
            if r:
                a=int(re.findall(r'\d+',r)[0]); d=VID[a:]; code=206; extra['Content-Range']=f'bytes {a}-{len(VID)-1}/{len(VID)}'
        elif re.match(r'/Users/usr/Items/m\d+$',p): d=item(int(p.split('m')[-1]))
        elif p=='/System/Info/Public': d={"Version":"10.11.0","ServerName":"fixture"}
        else: d={"Items":[],"TotalRecordCount":0}
        if not isinstance(d,bytes): d=json.dumps(d).encode()
        try:
            s.send_response(code); s.send_header('Content-Type',mime); s.send_header('Content-Length',str(len(d)))
            for k,v in extra.items(): s.send_header(k,v)
            s.end_headers(); s.wfile.write(d)
        except OSError: s.close_connection=True
    do_GET=do_POST=do_DELETE=go
ThreadingHTTPServer(('127.0.0.1',8096),H).serve_forever()
