import numpy as np
from scipy.io import wavfile
sr=48000; t=np.arange(sr*12)/sr
sw=0.1*np.sin(2*np.pi*20*12/np.log(1000)*(np.exp(t/12*np.log(1000))-1))      # sweep 20-20k @ -20 dBFS
gap=np.zeros(sr)
def kick(a):                                                                     # kick 4/4 120 bpm
    x=np.zeros(sr*4)
    for b in range(8):
        n=int(.3*sr); tt=np.arange(n)/sr; ph=2*np.pi*(50*tt+ 90*0.03*(1-np.exp(-tt/0.03)))
        x[b*sr//2:b*sr//2+n]+=a*np.sin(ph)*np.exp(-tt/0.09)
    return x
rng=np.random.default_rng(1); w=np.fft.rfft(rng.normal(size=sr*5)); f=np.maximum(np.fft.rfftfreq(sr*5,1/sr),20)
pk=np.fft.irfft(w/np.sqrt(f)); pk=np.clip(pk/pk.std()*0.35,-1,1)               # pink noise sangat keras
s50=0.5*np.sin(2*np.pi*50*np.arange(sr*2)/sr)
x=np.concatenate([gap,sw,gap,kick(0.6),gap,pk,gap,s50,gap]).astype('f4')
wavfile.write('in.wav',sr,np.stack([x,x],1))
