# 추세 · 변동성 · 팩터 · 레버리지 백테스트. wealth-methods-2026.md Part C.
# 자료 폴더에 Kenneth French 라이브러리(https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/data_library.html)의
# F-F_Research_Data_Factors(월 · daily), 6_Portfolios_2x3, _ME_Prior_12_2, _ME_OP_2x3 CSV를 풀어 둔다.
# 사용: python3 -I method-trend.py <자료 폴더>
import sys
import math,re
D=sys.argv[1].rstrip('/')+'/'
def section(fn,title=None,keylen=6):
    L=open(D+fn,encoding='latin-1').read().splitlines()
    i=0
    if title:
        i=next(k for k,l in enumerate(L) if title in l)
    out={};started=False
    for l in L[i:]:
        p=[x.strip() for x in l.split(',')]
        if len(p)>1 and re.fullmatch(r'\d{%d}'%keylen,p[0]):
            out[p[0]]=[float(x)/100 for x in p[1:]];started=True
        elif started: break
    return out
ff=section('F-F_Research_Data_Factors.csv')
months=sorted(ff); mkt={m:ff[m][0]+ff[m][3] for m in months}; rf={m:ff[m][3] for m in months}
idx=[1.0]
for m in months: idx.append(idx[-1]*(1+mkt[m]))
def sig_sma(i,n=10): # decide for month i using data to end of i-1
    return None if i<n else idx[i]>sum(idx[i-n+1:i+1])/n
def sig_abs(i,n=12):
    if i<n: return None
    c=1
    for m in months[i-n:i]: c*=1+rf[m]
    return idx[i]/idx[i-n]>c
def stats(rets,ms):
    v=1;peak=1;mdd=0
    for r in rets:
        v*=1+r;peak=max(peak,v);mdd=min(mdd,v/peak-1)
    n=len(rets);cagr=v**(12/n)-1
    ex=[r-rf[m] for r,m in zip(rets,ms)];mu=sum(ex)/n;sd=(sum((x-mu)**2 for x in ex)/(n-1))**.5
    return f'CAGR {cagr*100:5.2f}  vol {sd*12**.5*100:5.1f}  SR {mu/sd*12**.5:4.2f}  MDD {mdd*100:6.1f}'
def run(sig,start,end,cost=0.001,tax=0.0):
    ms=[m for m in months if start<=m<=end]
    hold=None;cash=1.0;basis=1.0;ytd=0.0;rets=[];sw=0;val=1.0;first=True
    for k,m in enumerate(ms):
        i=months.index(m)
        want=True if sig is None else sig(i)
        prev=val
        if first: hold=want; basis=val; first=False
        elif want!=hold:
            if hold: ytd+=val-basis
            val*=1-cost; sw+=1; hold=want; basis=val
        val*=1+(mkt[m] if hold else rf[m])
        if not hold and tax: pass
        if m.endswith('12') or k==len(ms)-1:
            if k==len(ms)-1 and hold: ytd+=val-basis
            if ytd>0 and tax:
                t=tax*ytd; f=1-t/val; val-=t; basis*=f
            ytd=0.0
        rets.append(val/prev-1)
    return rets,ms,sw
for a,b in [('192707','202610'),('192707','200612'),('200701','202610'),('201301','202610')]:
    print('== ',a,b)
    for name,s in [('hold',None),('sma10',sig_sma),('abs12',sig_abs)]:
        for c,t in [(0.001,0),(0.001,0.22)]:
            r,ms,sw=run(s,a,b,c,t)
            print(f'{name:6s} tax{int(t*100):2d} {stats(r,ms)}  switches/yr {sw/len(ms)*12:.2f}')
# volatility scaling, no leverage
d=section('F-F_Research_Data_Factors_daily.csv',keylen=8)
rv={}
for k,v in d.items(): rv.setdefault(k[:6],[]).append(v[0])
vol={m:(sum(x*x for x in v)/len(v)*252)**.5 for m,v in rv.items()}
print('== vol scaling w<=1, cost 0.1% per unit weight traded, pre-tax')
for a,b in [('192707','202610'),('200701','202610')]:
    ms=[m for m in months if a<=m<=b]
    print(a,b,'hold  ',stats([mkt[m] for m in ms],ms))
    for label,pw in [('invvol',1),('invvar',2)]:
        for tgt in (0.15,):
            rets=[];pw_=1.0;ws=[];turn=0
            for m in ms:
                i=months.index(m)
                w=min(1,(tgt/vol[months[i-1]])**pw)
                turn+=abs(w-pw_)
                rets.append(w*mkt[m]+(1-w)*rf[m]-0.001*abs(w-pw_));pw_=w;ws.append(w)
            print(a,b,label,tgt,stats(rets,ms),f'avg w {sum(ws)/len(ws):.2f} turnover/yr {turn/len(ms)*12:.2f}')
# long-only big-cap factor tilts vs market
print('== long-only big tilts, gross')
for fn,col,name,pub in [('6_Portfolios_2x3.csv',5,'BIG HiBM','199301'),('6_Portfolios_ME_Prior_12_2.csv',5,'BIG HiPRIOR','199401'),('6_Portfolios_ME_OP_2x3.csv',5,'BIG HiOP','201401')]:
    s=section(fn,'Average Value Weighted Returns -- Monthly')
    first=min(s)
    for a,b in [(max(first,'192707'),str(int(pub)-89)),(pub,'202610')]:
        ms=[m for m in months if a<=m<=b and m in s]
        def cg(x): 
            v=1
            for r in x: v*=1+r
            return v**(12/len(x))-1
        p=[s[m][col] for m in ms]; mk=[mkt[m] for m in ms]
        ex=[x-y for x,y in zip(p,mk)];mu=sum(ex)/len(ex);te=(sum((e-mu)**2 for e in ex)/(len(ex)-1))**.5
        print(f'{name:12s} {a}-{b} port {cg(p)*100:5.2f} mkt {cg(mk)*100:5.2f} diff {(cg(p)-cg(mk))*100:5.2f} TE {te*12**.5*100:4.1f}')
print('== sma length sensitivity 200701-202610 pretax / since')
for n in (6,8,9,10,11,12):
    r,ms,sw=run(lambda i,n=n:sig_sma(i,n),'200701','202610')
    print(n,stats(r,ms),f'sw/yr {sw/len(ms)*12:.2f}')
print('== daily 2x, financing=RF on 1x borrowed, fee 0.9%/yr')
days=sorted(d)
for a,b in [('19270701','20261030'),('20070101','20261030'),('20000101','20091231'),('20130101','20261030'),('20220101','20231231')]:
    for L,fee in [(1,0.0),(2,0.009),(3,0.009)]:
        v=1;pk=1;mdd=0;n=0
        for k in days:
            if a<=k<=b:
                x=d[k];m=x[0]+x[3]
                v*=1+L*m-(L-1)*x[3]-fee/252;n+=1
                pk=max(pk,v);mdd=min(mdd,v/pk-1)
        print(a,b,L,f'CAGR {(v**(252/n)-1)*100:6.2f} MDD {mdd*100:6.1f}')
