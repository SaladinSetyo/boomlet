import sys, numpy as np
from scipy.io import wavfile
from scipy.signal import correlate, butter, sosfiltfilt
sr,x=wavfile.read(sys.argv[1]); sr,y=wavfile.read(sys.argv[2]); x=x[:,0].astype(float); yL,yR=y[:,0].astype(float),y[:,1].astype(float); y=yL
print('len',len(x)/sr,len(y)/sr,'L==R',np.allclose(yL,yR,atol=1e-6),'NaN',np.isnan(y).any())
n=sr*14; c=correlate(y[:n+sr*6],x[:n],'valid',method='fft'); d=int(np.argmax(np.abs(c))); y=y[d:d+len(x)]; print('offset sampel',d)
db=lambda v:20*np.log10(np.maximum(v,1e-12))
# sweep response
f0=np.array([30,40,50,63,80,100,125,160,200,250,315,400,500,800,1000,2000,3150,4000,6300,8000,10000,14000]); T=12/np.log(1000)
print('respons sweep -20 dBFS:')
r=[]
for f in f0:
    i=int(sr*(1+T*np.log(f/20))); w=int(sr*min(0.35,max(0.05,12/f))); a=x[max(i-w//2,0):i+w//2]; b=y[max(i-w//2,0):i+w//2]
    r.append(db(np.sqrt((b**2).mean()))-db(np.sqrt((a**2).mean())))
print('  '.join(f'{f}:{v:+.1f}' for f,v in zip(f0,r)))
seg=lambda s,e:(x[int(s*sr):int(e*sr)],y[int(s*sr):int(e*sr)])
for nm,s,e in [('kick',14,18),('pink keras',19.2,24),('sinus 50Hz',25.5,27)]:
    a,b=seg(s,e); print(f'{nm:11s} masuk peak {db(abs(a).max()):.1f} rms {db(np.sqrt((a**2).mean())):.1f} | keluar peak {db(abs(b).max()):.1f} rms {db(np.sqrt((b**2).mean())):.1f}')
a,b=seg(25.5,26.5); F=np.abs(np.fft.rfft(b*np.hanning(len(b))))/len(b)*4; print('harmonik 50Hz:',{h:round(float(db(F[h-2:h+3].max())),1) for h in (50,100,150,200,250,300,400)})
a,b=seg(28.2,28.5) if len(y)>28.5*sr else seg(18.5,18.9); print('sisa saat hening', round(float(db(abs(b).max())),1))
