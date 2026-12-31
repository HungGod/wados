#!/usr/bin/env python3
"""Whether the phone's graphics driver stands still when one context of a
program has taken all the room for unfinished work (FD_MESA_DEBUG in
Containerfile says more). On the phone, with and without FD_MESA_DEBUG=inorder:
"page drew in …" is right; "PAGE STUCK" and exit code 1 is the fault. Once it's
right without, the setting can go."""
import ctypes as C, os, threading, time
E=C.CDLL("libEGL.so.1"); G=C.CDLL("libGLESv2.so.2"); vp=C.c_void_p
E.eglGetProcAddress.restype=vp
E.eglGetDisplay.restype=vp; E.eglGetPlatformDisplay.restype=vp; E.eglGetPlatformDisplay.argtypes=[C.c_uint,vp,vp]
E.eglInitialize.argtypes=[vp,vp,vp]; E.eglCreateContext.restype=vp; E.eglCreateContext.argtypes=[vp,vp,vp,vp]
E.eglMakeCurrent.argtypes=[vp,vp,vp,vp]; E.eglChooseConfig.argtypes=[vp,vp,vp,C.c_int,vp]
d=E.eglGetPlatformDisplay(0x31DD,None,None); print("init",E.eglInitialize(d,None,None)); E.eglBindAPI(0x30A0)
cfg=vp(); n=C.c_int(); E.eglChooseConfig(d,(C.c_int*5)(0x3040,0x40,0x3033,0,0x3038),C.byref(cfg),1,C.byref(n))
at=(C.c_int*3)(0x3098,3,0x3038)
a=E.eglCreateContext(d,cfg if n.value else None,None,at); b=E.eglCreateContext(d,cfg if n.value else None,a,at)
G.glGetString.restype=C.c_char_p; G.glClearColor.argtypes=[C.c_float]*4
def tex(s):
    t=C.c_uint(); G.glGenTextures(1,C.byref(t)); G.glBindTexture(0xDE1,t); G.glTexStorage2D(0xDE1,1,0x8058,s,s); return t
def cur(c): assert E.eglMakeCurrent(d,None,None,c)
px=(C.c_ubyte*(256*256*4))()
cur(b); print(G.glGetString(0x1F01).decode()); t=tex(256); G.glFinish()
cur(a)
ready=threading.Event(); go=threading.Event(); took=[]
def video():
    cur(a)
    for i in range(3000):
        x=tex(32); f=C.c_uint(); G.glGenFramebuffers(1,C.byref(f)); G.glBindFramebuffer(0x8D40,f)
        G.glFramebufferTexture2D(0x8D40,0x8CE0,0xDE1,x,0); G.glClearColor(i/3000,0,0,1); G.glClear(0x4000)
    ready.set(); go.wait()
E.eglMakeCurrent(d,None,None,None); T=threading.Thread(target=video,daemon=True); T.start(); ready.wait(20)
def page():
    cur(b); f=C.c_uint(); G.glGenFramebuffers(1,C.byref(f)); G.glBindFramebuffer(0x8D40,f); G.glFramebufferTexture2D(0x8D40,0x8CE0,0xDE1,t,0)
    for i in range(60):
        G.glBindTexture(0xDE1,t); G.glTexSubImage2D(0xDE1,0,0,0,256,256,0x1908,0x1401,px); G.glClear(0x4000); G.glFlush()
    took.append(1)
t0=time.monotonic(); P=threading.Thread(target=page,daemon=True); P.start(); P.join(6)
print("page drew in %.2fs"%(time.monotonic()-t0) if took else "PAGE STUCK after 6 s",flush=True)
os._exit(0 if took else 1)
