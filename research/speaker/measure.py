"""measure.py buat | hasil : banyak nada sekaligus (tahan bising) dan nada tunggal rendah (untuk distorsi)."""
import sys, json, warnings, numpy as np; warnings.filterwarnings('ignore')
from scipy.io import wavfile
from scipy.signal import correlate
sr=48000; DUR=8; db=lambda v:20*np.log10(np.maximum(v,1e-12))
def nada():
    o=[]
    for f in 63*2**(np.arange(49)/6):
        f=int(round(f)); 
        while any(abs(f-k*h)<4 for h in (50,60) for k in range(1,8)) or f in o: f+=1
        o.append(f)
    return np.array(o)
TN=nada(); BB=np.where(TN<400,10**(12/20),1.0); TG=[83,104,128,163,206,257]
t=np.arange(sr*DUR)/sr; LO=TN<400
def campur(F,rms):
    best=None
    for k in range(40):                                                                  # fase dengan puncak paling rendah
        ph=np.random.default_rng(k).uniform(0,2*np.pi,len(F)); v=sum(np.sin(2*np.pi*f*t[:sr]+p) for f,p in zip(F,ph)); c=abs(v).max()/v.std()
        if best is None or c<best[0]: best=(c,v)
    return np.tile(best[1]*10**(rms/20)/best[1].std(),DUR)
def bagian(lo,hi): return campur(TN[LO],lo),campur(TN[~LO],hi)[:sr*5]
LV={'asli2':(-12,-20),'music2':(-22,-22)}
n=int(.03*sr); r=np.hanning(2*n)
def fade(v): v=v.copy(); v[:n]*=r[:n]; v[-n:]*=r[n:]; return v
Z=lambda s:np.zeros(int(s*sr)); t1=np.arange(sr)/sr; S=[fade(10**(-10/20)*np.sin(2*np.pi*f*t1)) for f in TG]
SEG={k:bagian(*v) for k,v in LV.items()}
def susun(k):
    lo,hi=SEG[k]; v=[Z(1.2),fade(lo),Z(.5),fade(hi),Z(.5)]
    if k=='asli2': v+=[q for s in S for q in (s,Z(.25))]
    return np.concatenate(v+[Z(.6)])
A,B=susun('asli2'),susun('music2'); T1,T2=1.2,1.2+DUR+.5; T3=T2+5+.5
def olah(y,k,tunggal):
    x=susun(k); d=int(abs(correlate(y,x[int(T2*sr):int((T2+5)*sr)],'valid',method='fft')).argmax())-int(T2*sr); g=np.zeros(len(TN)); sn=np.zeros(len(TN))
    for m,t0,N,ref in ((LO,T1,7,SEG[k][0]),(~LO,T2,4,SEG[k][1])):
        a=d+int((t0+.6)*sr); W=y[a:a+N*sr].reshape(N,sr); X=np.fft.rfft(W.mean(0))*2/sr; Q=np.fft.rfft(W-W.mean(0),axis=1)*2/sr; R=abs(np.fft.rfft(ref[:sr]))*2/sr
        g[m]=db(abs(X[TN[m]]))-db(R[TN[m]]); sn[m]=db(abs(X[TN[m]]))-db(np.sqrt((abs(Q[:,TN[m]])**2).sum(0)/(N-1)/N))
    if not tunggal: return g,sn
    h=[]
    for i,f in enumerate(TG):
        s=d+int((T3+i*1.25+.15)*sr); v=y[s:s+int(.7*sr)]; v=v*np.hanning(len(v)); F=abs(np.fft.rfft(v,sr*2))*4/len(v); p=lambda q:F[int(2*q)-4:int(2*q)+5].max(); lat=np.median(F[int(2*f*1.3):int(2*f*1.7)])*2; h.append((db(p(f)),100*np.sqrt(sum(p(j*f)**2 for j in (2,3,4,5)))/p(f),db(p(f)/lat)))
    return g,sn,h
def halus(g): return np.convolve(np.pad(g,1,mode='edge'),np.ones(3)/3,'valid')
if sys.argv[1]=='buat':
    for nm,v in (('asli2',A),('music2',B)): wavfile.write(nm+'.wav',sr,np.stack([v,v],1).astype('f4')); print(nm,round(len(v)/sr,1),'dtk, puncak',round(float(db(abs(v).max())),1),'dBFS')
elif sys.argv[1]=='hasil':
    R={}
    for k,rf in (('asli2','rek_asli2.wav'),('music2','rek_music2.wav')):
        Y=wavfile.read(rf)[1].astype(float); print(k,'puncak L/R',db(abs(Y).max(0)).round(1),'| terpotong',[(abs(Y[:,c])>.98*abs(Y[:,c]).max()).sum() for c in (0,1)])
        for c in (0,1): R[k,c]=olah(Y[:,c],k,k=='asli2')
    m=lambda k,i:(R[k,0][i]+R[k,1][i])/2
    ga,gm=m('asli2',0),m('music2',0); sa,sm=np.minimum(R['asli2',0][1],R['asli2',1][1]),np.minimum(R['music2',0][1],R['music2',1][1])
    mid=(TN>=400)&(TN<=2000); print('tingkat tengah: asli',round(ga[mid].mean(),1),'music',round(gm[mid].mean(),1))
    # rata-rata sepertiga oktaf (3 nada)
    print('   Hz | asli  S/N | music S/N | music-asli'); a=ga-ga[mid].mean(); b=gm-ga[mid].mean()
    for i in range(0,len(TN),2): print(f'{TN[i]:6d} | {a[i]:+6.1f} {sa[i]:4.0f} | {b[i]:+6.1f} {sm[i]:4.0f} | {b[i]-a[i]:+5.1f}')
    for c in (0,1): print('nada tunggal kanal',c,[f'{f}Hz {q[0]-ga[mid].mean()+10:+.1f}dB dist {q[1]:.0f}% (S/N {q[2]:.0f})' for f,q in zip(TG,R['asli2',c][2])])
    print('beda kanal mik (L-R) maks',round(abs(R['asli2',0][0]-R['asli2',1][0])[sa>12].max(),1))
    np.savez('hasil2.npz',f=TN,asli=a,music=b,sa=sa,sm=sm)
