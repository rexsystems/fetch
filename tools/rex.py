"""Draws Rex and packs him for web/rex.js.

The shapes were traced by hand over his photo, then shaded with fur strokes in a fixed palette. Every moving
part is its own layer, so the page can turn his head, blink, wag and so on.

    pip install numpy opencv-python-headless pillow && python3 tools/rex.py

Writes public/img/rex.png (sitting still), rex-parts.png (the layers), rex-head.webp (his avatar) and the PARTS
line in web/rex.js.
"""
import json, re
from pathlib import Path
import cv2
import numpy as np
from PIL import Image
rng=np.random.default_rng(7)
W,H=144,152
K=.84; OX,OY=20,5
T=lambda pts:[(x*K+OX,y*K+OY) for x,y in pts]
def smooth(pts,n=10):
    p=np.array(pts,float); N=len(p); out=[]
    for i in range(N):
        a,b,c,d=p[i-1],p[i],p[(i+1)%N],p[(i+2)%N]
        for t in np.linspace(0,1,n,endpoint=False): out.append(.5*((2*b)+(-a+c)*t+(2*a-5*b+4*c-d)*t*t+(-a+3*b-3*c+d)*t**3))
    return np.array(out)
def tufts(p,step=4.5,amp=1.6,lean=.9):
    d=np.r_[0,np.cumsum(np.hypot(*np.diff(np.r_[p,p[:1]],axis=0).T))]; L=d[-1]; n=max(3,int(L/step)); P=np.r_[p,p[:1]]
    c=p.mean(0); out=[]
    for i in range(n):
        for f,k in ((0,-.25),(.5+rng.uniform(-.15,.15),1)):
            s=((i+f)/n*L)%L; q=np.array([np.interp(s,d,P[:,0]),np.interp(s,d,P[:,1])]); v=q-c; v/=np.hypot(*v)+1e-6
            out.append(q+v*amp*k*rng.uniform(.6,1.2)+np.array([0,lean*max(k,0)]))
    return np.array(out)
def mask(p):
    m=np.zeros((H*8,W*8),np.uint8); cv2.fillPoly(m,[np.round(np.array(p)*8).astype(np.int32)],255)
    m=(cv2.resize(m,(W,H),interpolation=cv2.INTER_AREA)>127).astype(np.uint8)
    o=cv2.morphologyEx(m,cv2.MORPH_OPEN,np.ones((2,2),np.uint8)); return o>0
yy,xx=np.mgrid[0:H,0:W].astype(float)
def strokes(m,flow,n,length=5,amp=.6):
    f=np.zeros((H,W),np.float32); ys,xs=np.where(m)
    if not len(xs): return f
    for _ in range(int(n*len(xs)/100)):
        i=rng.integers(len(xs)); x,y=float(xs[i]),float(ys[i]); v=amp*rng.choice([-1,1])*rng.uniform(.5,1)
        for _ in range(int(length*rng.uniform(.6,1.3))):
            X,Y=int(round(x)),int(round(y))
            if not(0<=X<W and 0<=Y<H) or not m[Y,X]: break
            f[Y,X]=v; dx,dy=flow(x,y); x+=dx; y+=dy
    return f
def unit(dx,dy):
    n=np.hypot(dx,dy)+1e-6; return dx/n,dy/n
nose=np.array(T([(43,66)])[0])
hf=lambda x,y: unit((x-nose[0])*1.0,(y-nose[1])*1.0+ (6 if y>nose[1] else -2))
bf=lambda x,y: unit((x-66)*.35,14)
def hexa(s): return [tuple(int(h[i:i+2],16) for i in (0,2,4)) for h in s.split()]
BLACK=hexa("0b0a14 15131f 211d2b 312a38 443a47")
BROWN=hexa("24171a 3a2521 553629 734b33 936542 b3854f")
TAN=hexa("4e3227 7a4f35 a06f43 c49358 deb67a f0d3a0")
WHITE=hexa("6d6880 918ca3 b6b1c2 d5d0d8 ebe7e6 fffaf0")
NOSE=hexa("08070f 15131f 2a2736 4a4759 77748a")
PINK=hexa("7c2c3f b5475a de7480 f49ba0")
class Layer:
    def __init__(s): s.a=np.zeros((H,W,4),np.uint8)
    def paint(s,m,ramp,base=.55,light=.5,flow=None,n=9,length=5,amp=.16,extra=None):
        """light falls from the top left"""
        dist=cv2.distanceTransform(np.pad(m.astype(np.uint8),1),cv2.DIST_L2,5)[1:-1,1:-1]; mx=dist.max()+1e-6
        h=np.sqrt(np.clip(dist/min(mx,14),0,1)); h=cv2.GaussianBlur(h.astype(np.float32),(0,0),2.2)
        gx=cv2.Sobel(h,cv2.CV_32F,1,0,ksize=3); gy=cv2.Sobel(h,cv2.CV_32F,0,1,ksize=3)
        sh=base+light*(gx*.5+gy*.85)*.9
        if flow is not None: sh=sh+strokes(m,flow,n,length,amp)
        if extra is not None: sh=sh+extra
        i=np.clip(np.floor(sh*len(ramp)),0,len(ramp)-1).astype(int); r=np.array(ramp,np.uint8)
        s.a[m,:3]=r[i[m]]; s.a[m,3]=255; return s
    def flat(s,m,c): s.a[m,:3]=c; s.a[m,3]=255; return s
    def dot(s,x,y,c):
        if 0<=x<W and 0<=y<H: s.a[y,x]=(*c,255)
        return s
    def outline(s,c=(13,11,22)):
        al=s.a[...,3]>0; k=cv2.getStructuringElement(cv2.MORPH_CROSS,(3,3)); o=cv2.dilate(al.astype(np.uint8),k)>0
        e=o&~al; s.a[e,:3]=c; s.a[e,3]=255; return s
    def clean(s):
        """a lone pixel reads as noise, so it takes the colour most of its neighbours have"""
        a=s.a.copy()
        for y in range(1,H-1):
            for x in range(1,W-1):
                if not a[y,x,3]: continue
                nb=[tuple(a[y+j,x+i]) for j in(-1,0,1) for i in(-1,0,1) if (i or j)]
                if tuple(a[y,x]) not in nb:
                    s.a[y,x]=max(set(nb),key=nb.count) if max(set(nb),key=nb.count)[3] else a[y,x]
        return s
    def img(s): return Image.fromarray(s.a)
grad=lambda x0,y0,x1,y1,v: np.clip(((xx-x0)*(x1-x0)+(yy-y0)*(y1-y0))/((x1-x0)**2+(y1-y0)**2+1e-6),0,1)*v
blob=lambda x,y,rx,ry,v: v*np.exp(-(((xx-x)/rx)**2+((yy-y)/ry)**2))
P=lambda x,y:(x*K+OX,y*K+OY)
def pblob(x,y,rx,ry,v): X,Y=P(x,y); return blob(X,Y,rx*K,ry*K,v)

def tail(ang):
    L=Layer(); base=np.array([104.,137.]); pts=[]; a=np.radians(ang)
    ctr=[base+np.array([np.sin(a*t)*34*t+2*t, -np.cos(a*t)*40*t+ (1-t)*2]) for t in np.linspace(0,1,14)]
    r=[4,5,6,6.8,7.4,7.8,8,8,7.6,7,6,4.8,3.4,1.6]
    lft,rgt=[],[]
    for i,(c,w) in enumerate(zip(ctr,r)):
        d=ctr[min(i+1,13)]-ctr[max(i-1,0)]; d/=np.hypot(*d)+1e-6; nrm=np.array([-d[1],d[0]]); lft.append(c+nrm*w); rgt.append(c-nrm*w)
    p=tufts(smooth(lft+rgt[::-1],4),4,1.8,0); m=mask(p); tip=((xx-ctr[8][0])*np.sin(a*.8)-(yy-ctr[8][1])*np.cos(a*.8)+np.sin(xx*1.3+yy)*1.4)>0
    fl=lambda x,y:unit(np.sin(a)*1.,-np.cos(a)*1.)
    L.paint(m,TAN,.42,.5,fl,12,6,.17); L.paint(m&tip,WHITE,.62,.5,fl,10,6,.15); return L.clean().outline()

def body(br=0):
    L=Layer(); s=1+br*.012
    B=lambda pts:[((x-66)*s+66,y) for x,y in pts]
    # haunches behind
    for sx in(-1,1):
        h=smooth([(66+sx*x,y) for x,y in [(26,104),(40,106),(47,118),(49,132),(46,144),(38,149),(24,148),(18,130)]])
        L.paint(mask(tufts(h,5,1.3)),TAN,.36,.55,bf,12,6,.18,blob(66+sx*40,122,9,10,.12))
        foot=smooth([(66+sx*x,y) for x,y in [(26,141),(38,139),(47,142),(49,147),(46,150.4),(28,150.4),(24,146)]])
        L.paint(mask(foot),WHITE,.6,.5,bf,6,4,.12)
        for t in(35,42): X=int(66+sx*t); [L.dot(X,y,WHITE[1]) for y in(147,148,149,150)]
    # chest and shoulders
    c=smooth(B([(34,70),(26,84),(24,100),(28,116),(36,126),(52,131),(66,133),(80,131),(96,126),(104,116),(108,100),(106,84),(98,70),(66,64)]))
    m=mask(tufts(c,5.5,2.2)); side=(np.abs(xx-66)>31+np.sin(yy*.7)*2.2)
    L.paint(m,WHITE,.66,.45,bf,13,8,.17,-blob(60,88,30,13,.34)-blob(66,124,30,8,.12)+blob(92,98,12,16,.10))
    L.paint(m&side&(yy<122),TAN,.5,.5,bf,12,7,.17,grad(66,80,66,122,-.12))
    # chest fur falling in points, a second row over the first
    for cx,cy,w,h0 in((50,103,17,16),(82,104,17,16),(66,112,20,17)):
        q=smooth([(cx-w,cy-6),(cx-w*.6,cy+h0*.55),(cx,cy+h0),(cx+w*.6,cy+h0*.55),(cx+w,cy-6),(cx,cy-14)]); q=mask(tufts(q,5,2.4,1.6))
        e=cv2.dilate(q.astype(np.uint8),np.ones((3,3),np.uint8))>0; e&=~q&(yy>cy)&m; L.flat(e,WHITE[1]); L.paint(q&m,WHITE,.7,.4,bf,12,8,.15,grad(cx,cy-8,cx,cy+h0,-.10))
    L.flat(mask([(50,120),(84,120),(84,149),(50,149)]),(72,60,82))
    # front legs and paws
    for sx,x0 in((-1,54),(1,79)):
        leg=smooth([(x0-9,118),(x0+9,118),(x0+8,134),(x0+9,143),(x0-9,143),(x0-8,134)]); lm=mask(tufts(leg,6,.8))
        e=(cv2.dilate(lm.astype(np.uint8),np.ones((1,3),np.uint8))>0)&~lm&(yy>126); L.flat(e,(56,48,66))
        L.paint(lm,WHITE,.66,.5,bf,8,7,.13,grad(0,150,0,118,-.05))
        paw=smooth([(x0-11,140),(x0-5,137),(x0+5,137),(x0+11,140),(x0+13,146),(x0+10,150.4),(x0-10,150.4),(x0-13,146)]); pm=mask(paw)
        e=(cv2.dilate(pm.astype(np.uint8),np.ones((3,3),np.uint8))>0)&~pm; L.flat(e&(yy<150),(56,48,66)); L.paint(pm,WHITE,.72,.55,bf,3,3,.1)
        for t in(-4,4): [L.dot(int(x0+t),y,WHITE[1] if y<149 else WHITE[0]) for y in(145,146,147,148,149,150)]
        for t in(-8,0,8): L.dot(int(x0+t),150,(40,34,48)); 
    # collar and tag
    col=(yy>86+((xx-66)/30.)**2*-7)&(yy<92+((xx-66)/30.)**2*-7)&(np.abs(xx-66)<35)&m
    L.paint(col,hexa("5e1d2b 8e2a35 bf3a3d e25a4b"),.5,.5); 
    return L.clean().outline()

def tag():
    L=Layer(); m=((xx-66)**2+(yy-99)**2)<5.4**2; L.flat(m,(247,206,46)); L.flat(m&(((xx-65)**2+(yy-98)**2)>4.6**2)&(xx+yy>165),(217,165,20))
    for d in(-1,0,1): L.dot(64,98+d,(13,11,22)); 
    for x,y in((65,97),(66,97),(65,98),(66,99),(67,100-0),(67,97)): pass
    pat=["###.","#..#","###.","#.#.","#..#"]
    for j,r in enumerate(pat):
        for i,ch in enumerate(r):
            L.dot(65+i-0,97+j,(24,33,63) if ch=="#" else (247,206,46))
    L.dot(64,98,(247,206,46)); L.dot(64,97,(247,206,46)); L.dot(64,99,(247,206,46)); L.dot(63,96,(255,244,190)); L.dot(64,95,(255,244,190))
    return L.outline()

def ear(side,lift=0):
    L=Layer()
    if side=='l': pts=[(20,14),(11,24),(4,37),(-1,48),(1,56),(8,62),(15,56),(20,44),(24,28)]
    else: pts=[(86,12),(95,21),(101,34),(105,49),(105,59),(100,66),(93,60),(88,46),(82,26)]
    piv=np.array((22,18) if side=='l' else (85,18),float); a=np.radians(lift*(1 if side=='l' else -1))
    R=np.array([[np.cos(a),-np.sin(a)],[np.sin(a),np.cos(a)]]); pts=[(R@(np.array(p)-piv)+piv) for p in pts]
    m=mask(tufts(smooth(T(pts)),6,1.1,.6)); fl=lambda x,y:unit((-.35 if side=='l' else .35),1)
    x,y=(9,38) if side=='l' else (98,40)
    L.paint(m,BLACK+[BROWN[2],BROWN[3]],.38,.5,fl,12,7,.15,pblob(x,y-14,9,10,.26)); return L.clean().outline()

def head():
    L=Layer()
    sil=[(14,24),(21,13),(31,6),(42,2),(52,1),(64,3),(76,7),(86,14),(93,24),(97,38),(99,54),(98,68),(92,79),(82,86),(72,94),(63,103),(50,106),(38,105),(26,100),(18,91),(10,82),(5,70),(5,54),(8,38)]
    m=mask(tufts(smooth(T(sil)),6,1.5,.6))
    L.paint(m,BROWN,.50,.5,hf,13,7,.17,pblob(76,22,16,14,.16)+pblob(24,20,12,10,.10)-pblob(50,52,60,12,.05))
    def patch(pts,ramp,base,n=12,amp=.15,ex=None,step=5,ta=1.7,length=6): 
        q=mask(tufts(smooth(T(pts)),step,ta,0))&m; L.paint(q,ramp,base,.3,hf,n,length,amp,ex); return q
    # dark lower cheeks, then the mask round the eyes
    patch([(4,56),(12,58),(22,62),(29,70),(28,86),(20,93),(10,84),(3,72)],BLACK,.42)
    patch([(63,66),(72,70),(84,62),(100,52),(101,70),(92,82),(80,85),(68,84),(62,78)],BLACK,.40)
    patch([(13,30),(22,23),(34,24),(43,30),(45,40),(41,48),(33,52),(27,48),(18,44),(12,40)],BLACK,.40)
    patch([(53,28),(61,22),(70,23),(77,30),(80,41),(75,48),(66,51),(58,49),(54,41)],BLACK,.40)
    # tan above the eyes and on the cheeks
    patch([(20,27),(26,24),(33,26),(35,29),(28,29),(21,31)],TAN,.42,8,.14,None,4,1)
    patch([(64,27),(71,26),(77,31),(80,38),(76,37),(70,31),(64,30)],TAN,.55,8,.14,None,4,1)
    patch([(16,48),(22,47),(26,54),(27,62),(22,65),(16,60)],TAN,.36,12,.16,None,4,1.4)
    patch([(78,48),(86,46),(89,56),(84,66),(77,66),(73,58)],TAN,.44,12,.16,None,4,1.4)
    # chin
    ch=patch([(20,86),(30,92),(43,95),(57,94),(66,88),(74,88),(70,97),(62,104),(50,108),(37,107),(25,101),(19,93)],WHITE,.52,13,.15,-pblob(44,97,24,4,.20))
    # blaze running into the muzzle
    bl=patch([(37,9),(43,3),(50,1),(56,3),(57,12),(54,24),(53,36),(57,46),(62,54),(65,66),(66,79),(63,89),(55,94),(43,95),(31,92),(25,83),(26,69),(31,58),(38,50),(44,42),(46,32),(42,20)],WHITE,.76,11,.13,-pblob(49,36,7,9,.24)-pblob(28,80,5,12,.18)-pblob(63,80,5,12,.12)+pblob(50,12,7,9,.08),4.5,1.3)
    # mouth
    lip=(28,20,34)
    def line(pts,c,t=1):
        q=np.array(T(pts)); cur=[]
        for i in range(len(q)-1):
            for t_ in np.linspace(0,1,24): cur.append(q[i]*(1-t_)+q[i+1]*t_)
        for x,y in cur: L.dot(int(round(x)),int(round(y)),c); (t>1) and L.dot(int(round(x)),int(round(y))+1,c)
    line([(42.5,82),(42.5,90)],lip)
    line([(42,90),(37,93),(31,92),(26,87)],lip,2); line([(43,90),(49,94),(57,93),(64,86)],lip,2)
    # nose
    n=mask(smooth(T([(30,72),(33,66.5),(42,65),(51,66.5),(54.5,72),(52,79),(46,84),(42.5,85),(38,84),(32,79)])))
    L.paint(n,NOSE,.34,.55,None,extra=pblob(42,68,9,2.6,.55)-pblob(42,80,12,5,.1))
    for sx in(-1,1):
        X,Y=P(42.5+sx*6.2,76); q=((xx-X)/2.7)**2+((yy-Y)/2.2)**2<1; L.flat(q,NOSE[0]); X2=int(round(X+sx*2.2)); L.dot(X2,int(Y)+2,NOSE[3]); L.dot(X2-sx,int(Y)+3,NOSE[3])
    X,Y=map(int,P(39,67)); [L.dot(X+i,Y,(150,150,176)) for i in range(4)]; L.dot(X+1,Y-0,(205,206,224)); L.dot(X+2,Y,(205,206,224))
    L.clean()
    # freckles: the photo has a speckled muzzle, thick along the edges and between the eyes
    fre=[(33,57,2),(37,54,1),(41,58,2),(46,55,1),(52,58,2),(57,60,2),(34,62,1),(60,65,2),(58,71,1),(62,76,2),(57,79,2),(60,85,1),(28,73,2),(28,80,1),(31,85,2),(55,86,2),(40,50,1),(50,51,2),(62,70,1),(45,61,1),(54,64,1),(27,77,1),(63,81,1),(34,88,1),(52,89,1),(47,47,1),(43,53,1),(56,67,1),(30,66,2)]
    for x,y,k in fre:
        X,Y=map(int,P(x,y)); L.dot(X,Y,WHITE[1]); (k>1) and (L.dot(X+1,Y,WHITE[1]),L.dot(X+(x%2),Y+1,WHITE[2])) or L.dot(X+1,Y+(y%2),WHITE[2])
    # eye sockets: a lighter lower lid makes him look tired and serious, like in the photo
    for cx,cy in((30.5,37.5),(66.5,38.5)):
        X,Y=map(lambda v:int(round(v)),P(cx,cy))
        for dx in range(-4,5): L.dot(X+dx,Y+3+(abs(dx)<3),BROWN[3]); L.dot(X+dx,Y+4+(abs(dx)<3),BLACK[3])
    L.outline(); 
    return L,m

EYES=[tuple(int(round(v)) for v in P(*c)) for c in((30.5,37.5),(66.5,38.5))]
def eyes(kind):
    L=Layer(); D=(9,8,16)
    for k,(X,Y) in enumerate(EYES):
        if kind=='open':
            rows={-2:(-3,3),-1:(-4,4),0:(-4,4),1:(-4,4),2:(-3,3)}
            for j,(a,b) in rows.items():
                for i in range(a,b+1): L.dot(X+i,Y+j,D if abs(i)==4 or j==-2 else (112,62,30))
            for i in range(-3,4): L.dot(X+i,Y+2,D); 
            for i in range(-3,4): L.dot(X+i,Y+1,(168,101,46)); L.dot(X+i,Y-1,(74,40,24))
            L.dot(X-3,Y,(226,220,214)); L.dot(X+3,Y,(226,220,214)); L.dot(X-3,Y+1,(200,190,188)); L.dot(X+3,Y+1,(200,190,188))
            for i in range(-4,5): L.dot(X+i,Y-3+(abs(i)>3),(24,18,26)); 
        elif kind=='half':
            for j in(-3,-2,-1): 
                for i in range(-4,5): L.dot(X+i,Y+j,(36,28,38) if j<-1 else D)
            for i in range(-4,5): L.dot(X+i,Y+2-(0),D)
            for i in range(-3,4): L.dot(X+i,Y,(74,40,24)); L.dot(X+i,Y+1,(140,82,38))
        elif kind=='shut':
            for j in range(-3,3):
                w=4 if -2<=j<=1 else 3
                for i in range(-w,w+1): L.dot(X+i,Y+j,BROWN[2] if j<-1 else BROWN[3])
            for i in range(-5,6): L.dot(X+i,Y+1+(abs(i)<4),D)
        elif kind=='happy':
            for j in range(-3,3):
                w=5 if -1<=j<=1 else 4
                for i in range(-w,w+1): L.dot(X+i,Y+j,BROWN[3] if j<0 else BROWN[2])
            for i in range(-5,6):
                y=Y+1-(abs(i)<5)-(abs(i)<3); L.dot(X+i,y,D); (abs(i)<5) and L.dot(X+i,y+1,D)
    return L
def jaw(k):
    """mouth open: 1 a little, 2 wide, with the tongue out"""
    L=Layer(); d=(0,5,9)[k]
    x0,y0=P(42.5,91); 
    inside=mask(smooth([(x0-8,y0+2),(x0,y0+1.4),(x0+9,y0+2),(x0+7,y0+d+1),(x0,y0+d+3),(x0-6.5,y0+d+1)])); L.flat(inside,(52,16,34))
    t=mask(smooth([(x0-6,y0+1.5),(x0+6,y0+1.5),(x0+6.5,y0+d+4),(x0+3.5,y0+d+7.5),(x0-3.5,y0+d+7.5),(x0-6.5,y0+d+4)])); 
    e=(cv2.dilate(t.astype(np.uint8),np.ones((3,3),np.uint8))>0)&~t; L.flat(e&(yy>y0+1),(74,22,40)); L.paint(t,PINK,.62,.6); [L.dot(int(x0),int(y0)+j,PINK[1]) for j in range(3,int(d)+5)]
    return L
def ballm():
    L=Layer(); x0,y0=P(43,95); r=8.6; m=(xx-x0)**2+(yy-y0)**2<r*r; L.flat(m,(247,206,46)); L.flat(m&((xx-x0+2)**2+(yy-y0+2.4)**2>(r*.98)**2),(217,165,20))
    for sx in(-1,1):
        q=np.abs(np.hypot(xx-(x0+sx*11.5),yy-y0)-7.6)<.62; L.flat(m&q,(255,248,214))
    L.dot(int(x0)-4,int(y0)-5,(255,240,170)); L.dot(int(x0)-3,int(y0)-6,(255,240,170)); return L.outline()
if __name__=='__main__':
    home=Path(__file__).resolve().parent.parent; root=home/'public'
    parts={'tail0':tail(30),'tail1':tail(44),'tail2':tail(58),'body':body(),'tag':tag(),'head':head()[0],
           'earl0':ear('l',0),'earl1':ear('l',9),'earr0':ear('r',0),'earr1':ear('r',9),
           'open':eyes('open'),'half':eyes('half'),'shut':eyes('shut'),'happy':eyes('happy'),'jaw1':jaw(1),'jaw2':jaw(2),'ball':ballm()}
    boxes={k:v.img().getbbox() for k,v in parts.items()}
    order=sorted(parts,key=lambda k:-(boxes[k][3]-boxes[k][1])); SW=320; x=y=row=0; at={}
    for k in order:
        a,b,c,d=boxes[k]; w,h=c-a,d-b
        if x+w>SW: x,y,row=0,y+row+1,0
        at[k]=[x,y,w,h,a,b]; x+=w+1; row=max(row,h)
    sheet=Image.new('RGBA',(SW,y+row))
    for k,(X,Y,w,h,a,b) in at.items(): sheet.paste(parts[k].img().crop(boxes[k]),(X,Y))
    def still(names):
        im=Image.new('RGBA',(W,H))
        for n in names: im.alpha_composite(parts[n].img())
        if 'open' in names:
            for X,Y in EYES:
                for i in(-1,0,1):
                    for j in(-1,0,1): im.putpixel((X+i,Y+j),(9,8,16,255))
                im.putpixel((X-1,Y-1),(255,255,255,255))
        return im
    face=['head','earl0','earr0','open']; rex=still(['tail0','body','tag']+face)
    def save(im,name):
        n=len(im.getcolors(9999)); im=im.quantize(min(n,256),method=Image.Quantize.FASTOCTREE,dither=0) if n<=256 else im
        im.save(root/'img'/name,optimize=True); print(name,im.size,n,'colours',(root/'img'/name).stat().st_size,'bytes')
    save(rex,'rex.png'); save(sheet,'rex-parts.png')
    head_=still(['body','tag']+face).crop((8,0,120,112)); av=Image.new('RGBA',(112,112),'#2a4fd0'); av.alpha_composite(head_); av.resize((448,448),0).convert('RGB').save(root/'img'/'rex-head.webp',lossless=True)
    line='const PARTS = '+json.dumps({'eyes':[list(e) for e in EYES],**at},separators=(',',':'))+';'
    js=home/'web'/'rex.js'
    if js.exists(): js.write_text(re.sub(r'const PARTS = .*;',line,js.read_text(),count=1))
