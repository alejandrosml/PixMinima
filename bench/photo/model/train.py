"""Fit a two-head MLP on observed DEFLATE lengths. No test observations enter the fit."""
import argparse
import hashlib
from pathlib import Path
import numpy as np


def read(path, expected):
    a = np.loadtxt(path, delimiter=",")
    assert a.shape == (expected,22) and np.isfinite(a).all()
    x = a[:,:18]
    n, extra, zen, quick = a[:,18:].T
    # Residual correction to literal entropy and relative price of scalar Extra.
    y = np.stack((zen * 8 / n - x[:,0], (extra - zen) * 8 / n), axis=1)
    return x, y, n, extra, zen, quick


def train(x, y):
    rng = np.random.default_rng(20261220)
    mu = x.mean(axis=0)
    sigma = x.std(axis=0).clip(1e-6)
    x = ((x-mu) / sigma).clip(-5,5)
    scale = np.array([0.3,0.12])
    y = y / scale
    params=[]
    for a,b in [(18,32),(32,16),(16,2)]:
        params += [rng.standard_normal((a,b))*np.sqrt(1.5/a), np.zeros(b)]
    m=[np.zeros_like(p) for p in params]
    v=[np.zeros_like(p) for p in params]
    step=0
    for epoch in range(260):
        rate = 0.0025 * (0.08 + 0.92*np.cos(np.pi*epoch/520)**2)
        order=rng.permutation(len(x))
        for start in range(0,len(order),128):
            ids=order[start:start+128]
            a=x[ids]
            w1,b1,w2,b2,w3,b3=params
            b=np.maximum(0,a@w1+b1)
            c=np.maximum(0,b@w2+b2)
            error=c@w3+b3-y[ids]
            d=error.clip(-0.25,0.25)/len(ids)
            dc=(d@w3.T)*(c>0)
            db=(dc@w2.T)*(b>0)
            grads=[a.T@db,db.sum(axis=0),b.T@dc,dc.sum(axis=0),c.T@d,d.sum(axis=0)]
            step+=1
            for i,(p,g) in enumerate(zip(params,grads)):
                m[i]=0.9*m[i]+0.1*g
                v[i]=0.999*v[i]+0.001*g*g
                p-=rate * m[i] / (1-0.9**step) / (np.sqrt(v[i]/(1-0.999**step))+1e-8)
    params[-2]*=scale
    params[-1]*=scale
    return [np.asarray(p,dtype='<f4') for p in (mu,sigma,*params)]


def predict(model,x):
    mu, sigma, w1,b1,w2,b2,w3,b3 = model
    a = ((x-mu)/sigma).clip(-5,5)
    b = np.maximum(0,a@w1+b1)
    c = np.maximum(0,b@w2+b2)
    return c@w3+b3


def evaluate(model, dataset):
    x,y,n,extra,zen,quick = dataset
    pred=predict(model,x)
    size=pred[:,0]+x[:,0]
    print('band count',len(n))
    for label,value in [('entropy',x[:,0]),('miniz-6',8*quick/n),('network',size),('oracle',8*zen/n)]:
        cost=value.reshape(-1,9)[:,:5]
        true=zen.reshape(-1,9)[:,:5]
        winner=np.argmin(cost,axis=1)
        actual=true[np.arange(len(true)),winner]
        print(label,'mean absolute error (bits/byte)',round(float(abs(value-8*zen/n).mean()),6),
              'exact best filter',int(np.sum(actual==true.min(axis=1))),'of',len(true),
              'total bytes',int(actual.sum()),'excess bytes',int((actual-true.min(axis=1)).sum()))
    for i,label in enumerate(['all','horizontal','raw','planar','ordered']):
        mask=np.ones(len(n),dtype=bool) if not i else np.arange(len(n))%9==i+4
        try_extra=(pred[:,1] < 0.025) & mask
        gain=(zen-extra).clip(0)
        print(label,'extra tries',int(try_extra.sum()),'of',int(mask.sum()),'gains in bytes',
              int(gain[try_extra].sum()),'of',int(gain[mask].sum()))


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('data',type=Path)
    p.add_argument('out',type=Path)
    p.add_argument('--evaluate',action='store_true')
    args=p.parse_args()
    train_set=read(args.data/'train.txt',7200)
    weights=train(*train_set[:2])
    blob=b''.join(a.tobytes() for a in weights)
    if args.evaluate:
        assert args.out.read_bytes()==blob
        test=read(args.data/'test.txt',3600)
        evaluate(weights,test)
    else:
        with args.out.open('xb') as f:
            f.write(blob)
        evaluate(weights,train_set)
    print('SHA-256',hashlib.sha256(blob).hexdigest())
