# cmp.py <in> <out...>: tenaga tiap pita dan ketajaman pukulan dibanding asli
import sys, warnings, numpy as np; warnings.filterwarnings('ignore')
from scipy.io import wavfile
from scipy.signal import butter,sosfiltfilt,correlate
db=lambda v:20*np.log10(max(float(v),1e-9)); sr=48000
rd=lambda p: wavfile.read(p)[1].astype(float)
x=rd(sys.argv[1]); mx=x.mean(1); B=[(60,120),(120,250),(250,500),(500,2000),(2000,5000),(5000,16000)]
def band(m,a,b): return sosfiltfilt(butter(4,[a,b],'band',fs=sr,output='sos'),m)
from scipy.ndimage import uniform_filter1d
def env(b,ms): return np.sqrt(np.maximum(uniform_filter1d(b**2,int(sr*ms/1000)),0)+1e-12)
def punch(b): f=env(b,8); s=env(b,400); return db(np.percentile(f/s,98))
def row(n,m,full):
    print(f'{n:12s} peak {db(abs(full).max()):5.1f} rms {db(np.sqrt((full**2).mean())):6.1f} | level dB '+' '.join(f'{a}-{b}:{db(np.sqrt((band(m,a,b)**2).mean())):.1f}' for a,b in B)
      +f' | hentakan kick {punch(band(m,70,220)):.1f} klik {punch(band(m,2000,6000)):.1f} treble {punch(band(m,6000,15000)):.1f} | >0.9: {100*(abs(full)>0.9).mean():.2f}%')
row('asli',mx,x)
for p in sys.argv[2:]:
    y=rd(p); c=correlate(y[:sr*9].mean(1),mx[:sr*6],'valid',method='fft'); d=int(np.argmax(abs(c))); y=y[d:d+len(x)]; row(p,y.mean(1),y)
