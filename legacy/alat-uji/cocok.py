"""cocok.py <eq_mati.wav> <eq_nyala.wav>: ukur EQ Spotify sebenarnya, lalu cari 6 biquad yang meniru kurvanya."""
import sys, warnings, numpy as np; warnings.filterwarnings('ignore')
from scipy.io import wavfile
from scipy.signal import correlate, csd, welch, coherence
from scipy.optimize import least_squares
sr=48000; rd=lambda p: wavfile.read(p)[1].astype(float)
a,b=rd(sys.argv[1]),rd(sys.argv[2])
q=b[sr*10:sr*30].mean(1); c=correlate(a.mean(1),q,'valid',method='fft'); i=int(np.argmax(abs(c))); off=i-sr*10
s0=max(0,-off); n=min(len(b)-s0,len(a)-(s0+off)); b=b[s0:s0+n]; a=a[s0+off:s0+off+n]
print(f'geser {off/sr:.3f} dtk, potongan sama {n/sr:.1f} dtk, korelasi {np.corrcoef(a.mean(1),b.mean(1))[0,1]:.3f}')
f,P=csd(a[:,0],b[:,0],sr,nperseg=16384); _,X=welch(a[:,0],sr,nperseg=16384); _,C=coherence(a[:,0],b[:,0],sr,nperseg=16384)
H=20*np.log10(abs(P)/X); g=np.geomspace(30,16000,90); ok=(f>20)&(C>0.5)
h=np.array([np.median(H[(f>x/1.06)&(f<x*1.06)&ok]) if ((f>x/1.06)&(f<x*1.06)&ok).any() else np.nan for x in g]); co=np.array([np.median(C[(f>x/1.06)&(f<x*1.06)]) for x in g])
m=~np.isnan(h); print('koherensi median',round(float(np.median(co)),3))
def bq(t,F,G,Q,w):
    A=10**(G/40); w0=2*np.pi*F/sr; al=np.sin(w0)/2/Q; cs=np.cos(w0); r=2*np.sqrt(A)*al
    if t=='peaking': B=[1+al*A,-2*cs,1-al*A]; D=[1+al/A,-2*cs,1-al/A]
    elif t=='lowshelf': B=[A*((A+1)-(A-1)*cs+r),2*A*((A-1)-(A+1)*cs),A*((A+1)-(A-1)*cs-r)]; D=[(A+1)+(A-1)*cs+r,-2*((A-1)+(A+1)*cs),(A+1)+(A-1)*cs-r]
    else: B=[A*((A+1)+(A-1)*cs+r),-2*A*((A-1)+(A+1)*cs),A*((A+1)+(A-1)*cs-r)]; D=[(A+1)-(A-1)*cs+r,2*((A-1)-(A+1)*cs),(A+1)-(A-1)*cs-r]
    z=np.exp(-1j*w); return 20*np.log10(abs((B[0]+B[1]*z+B[2]*z*z)/(D[0]+D[1]*z+D[2]*z*z)))
T=['lowshelf','peaking','peaking','peaking','peaking','highshelf']; F0=[60,150,400,1000,2400,12000]; G0=[8.2,12,5.4,-1,3.7,6.8]
w=2*np.pi*g/sr
mod=lambda p: p[0]+sum(bq(T[k],np.exp(p[1+k]),p[7+k],np.exp(p[13+k]),w) for k in range(6))
p0=np.r_[0,np.log(F0),G0,np.log([.7]*6)]
lo=np.r_[-24,np.log(F0)-.45,[-6]*6,[np.log(.35)]*6]; hi=np.r_[24,np.log(F0)+.45,[16]*6,[np.log(3)]*6]
wt=np.clip(co[m],.1,1); R=least_squares(lambda p:(mod(p)[m]-h[m])*wt,p0,bounds=(lo,hi),loss='soft_l1'); p=R.x; e=mod(p)[m]-h[m]
print('kurva terukur (dB):',' '.join(f'{x:.0f}:{v:+.1f}' for x,v in list(zip(g,h))[::6])); print(f'selisih tiruan: rms {np.sqrt((e**2).mean()):.2f} dB, maks {abs(e).max():.2f} dB')
print('KURVA =',[(T[k],round(float(np.exp(p[1+k])),1),round(float(p[7+k]),2),round(float(np.exp(p[13+k])),3)) for k in range(6)]); print('AWALAN =',round(float(p[0]),2))
