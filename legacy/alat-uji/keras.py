"""keras.py buat <wav> | ukur <in> <out>: lagu buatan (kick + bass + hi-hat + pad) pada tiga tingkat kerapatan, untuk melihat kerja limiter."""
import sys, warnings, numpy as np; warnings.filterwarnings('ignore')
from scipy.io import wavfile
from scipy.signal import butter, sosfilt, correlate
sr=48000; N=8*sr; db=lambda v:20*np.log10(max(float(v),1e-9)); rng=np.random.default_rng(3)
def lagu():
    t=np.arange(N)/sr; x=0.22*np.sin(2*np.pi*55*t)+0.10*np.sin(2*np.pi*110*t)
    for f in (220,277,330,440): x+=0.05*np.sin(2*np.pi*f*t+f)
    x+=0.10*sosfilt(butter(2,[300,3000],'band',fs=sr,output='sos'),rng.normal(size=N))
    hh=sosfilt(butter(4,7000,'high',fs=sr,output='sos'),rng.normal(size=N))
    for b in range(16):
        i=b*sr//2; n=int(.3*sr); tt=np.arange(n)/sr; x[i:i+n]+=0.75*np.sin(2*np.pi*(50*tt+3*(1-np.exp(-tt/.03))))*np.exp(-tt/.09)
        for k in (0,sr//4): m=int(.05*sr); x[i+k:i+k+m]+=0.25*hh[i+k:i+k+m]*np.exp(-np.arange(m)/sr/.015)
    return x/abs(x).max()
if sys.argv[1]=='buat':
    x=lagu(); y=[np.zeros(sr)]
    for g in (0.35,1.0,2.5): y+=[0.98*np.clip(g*x,-1,1),np.zeros(sr)]      # pelan, normal, sangat padat
    y=np.concatenate(y).astype('f4'); wavfile.write(sys.argv[2],sr,np.stack([y,y],1)); sys.exit()
x=wavfile.read(sys.argv[2])[1].astype(float)[:,0]; y=wavfile.read(sys.argv[3])[1].astype(float)[:,0]
d=int(np.argmax(abs(correlate(y[:sr*12],x[:sr*9],'valid',method='fft')))); y=y[d:]
for i,n in enumerate(('pelan','normal','sangat padat')):
    s=slice(int((1+9*i)*sr+sr),int((1+9*i)*sr+7*sr)); a,b=x[s],y[s]
    r=lambda v:db(np.sqrt((v**2).mean())); print(f'{n:13s} masuk rms {r(a):6.1f} peak {db(abs(a).max()):5.1f} | keluar rms {r(b):6.1f} peak {db(abs(b).max()):5.1f} | >0.9: {100*(abs(b)>.9).mean():5.2f}%')
