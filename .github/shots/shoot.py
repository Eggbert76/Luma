# Drives the installed Fynvi 4.4.0 against server.py and saves screenshots.
import ctypes as C,subprocess,time,sys,os
from ctypes import wintypes as W
from PIL import ImageGrab
u=C.windll.user32;C.windll.shcore.SetProcessDpiAwareness(1)
u.FindWindowExW.argtypes=[W.HWND,W.HWND,C.c_wchar_p,C.c_wchar_p];u.FindWindowExW.restype=W.HWND
u.SendMessageW.argtypes=[W.HWND,C.c_uint,C.c_size_t,C.c_wchar_p];u.PostMessageW.argtypes=[W.HWND,C.c_uint,C.c_size_t,C.c_ssize_t]
u.GetWindowLongW.argtypes=[W.HWND,C.c_int];u.SetWindowPos.argtypes=[W.HWND,W.HWND]+[C.c_int]*4+[C.c_uint];u.SetForegroundWindow.argtypes=[W.HWND]
out=sys.argv[2];os.makedirs(out,exist_ok=True)
subprocess.Popen([sys.argv[1]]);time.sleep(6)
h=u.FindWindowExW(None,None,'FynviWindow',None);assert h
ed=[];e=None
while (e:=u.FindWindowExW(h,e,'EDIT',None)): ed.append(e)
pw=next(i for i,x in enumerate(ed) if u.GetWindowLongW(x,-16)&0x20)
order=(0,1,2) if pw==2 else (3,2,1)
u.SetWindowPos(h,None,0,0,1600,900,0x40);u.SetForegroundWindow(h);time.sleep(1)
for i,t in zip(order,('http://127.0.0.1:8096','Alex','demo')): u.SendMessageW(ed[i],12,0,t)
u.PostMessageW(h,0x100,13,0);time.sleep(9)
def at(x,y): u.SetCursorPos(x-3,y);time.sleep(.15);u.SetCursorPos(x,y);time.sleep(.4)
def click(x,y): at(x,y);u.mouse_event(2,0,0,0,0);time.sleep(.05);u.mouse_event(4,0,0,0,0);time.sleep(.3)
def shot(n): ImageGrab.grab((0,0,1600,900)).save(f'{out}/{n}.png');print(n,flush=True)
def key(k): u.keybd_event(k,0,0,0);u.keybd_event(k,0,2,0);time.sleep(1)
log=lambda:[l for l in open('server.log') if 'LocalTrailers' in l]
# Step the spotlight on to the chosen title.
for _ in range(8):
    if log() and '/lanterns/' in log()[-1]: break
    click(1535,234);time.sleep(4)
time.sleep(5);at(1590,455);time.sleep(.6);shot('home')
click(326,40);time.sleep(4);at(1590,455);time.sleep(1);shot('library')
click(421,40);time.sleep(3);click(300,300);time.sleep(6);at(1590,455);time.sleep(1);shot('title')
key(0x1B);click(326,40);time.sleep(3);click(360,300);time.sleep(4);click(364,507);time.sleep(9);at(700,420);time.sleep(.5);shot('playing')
