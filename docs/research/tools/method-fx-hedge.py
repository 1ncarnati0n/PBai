# 원화 투자자의 미국 주식 환헤지 비교. wealth-methods-2026.md Part A 3-1.
# 자료 폴더에 DEXKOUS.csv(https://fred.stlouisfed.org/graph/fredgraph.csv?id=DEXKOUS)와
# ff.zip(https://mba.tuck.dartmouth.edu/pages/faculty/ken.french/ftp/F-F_Research_Data_Factors_CSV.zip)을 둔다.
# 사용: python3 -I method-fx-hedge.py <자료 폴더>
import csv,io,zipfile,sys,math
d=sys.argv[1]
px={}
for r in csv.DictReader(open(d+'/DEXKOUS.csv')):
    v=r['DEXKOUS']
    if v not in('','.'): px[r['observation_date'][:7].replace('-','')]=float(v)
z=zipfile.ZipFile(d+'/ff.zip'); t=z.read(z.namelist()[0]).decode('latin1').splitlines()
m={}
for l in t:
    p=[x.strip() for x in l.split(',')]
    if len(p)>=5 and len(p[0])==6 and p[0].isdigit():
        m[p[0]]=(float(p[1])+float(p[4]))/100
ks=sorted(k for k in m if k in px)
rows=[]
for a,b in zip(sorted(px),sorted(px)[1:]):
    if b in m: rows.append((b,m[b],px[b]/px[a]-1))
def sd(x):
    mu=sum(x)/len(x); return math.sqrt(sum((v-mu)**2 for v in x)/(len(x)-1))
def corr(x,y):
    a=sum(x)/len(x);b=sum(y)/len(y)
    return sum((i-a)*(j-b) for i,j in zip(x,y))/math.sqrt(sum((i-a)**2 for i in x)*sum((j-b)**2 for j in y))
def mdd(x):
    w=pk=1;worst=0
    for v in x:
        w*=1+v;pk=max(pk,w);worst=min(worst,w/pk-1)
    return worst
print('data',rows[0][0],rows[-1][0])
for s,e in [('198105','199712'),('199801','209912'),('200001','200912'),('201001','201912'),('201501','209912'),('202001','209912'),('202201','209912'),('202501','209912')]:
    sub=[r for r in rows if s<=r[0]<=e]
    h=[r[1] for r in sub];f=[r[2] for r in sub];u=[(1+a)*(1+b)-1 for _,a,b in sub]
    print(s,sub[-1][0],len(sub),'corr %.2f fxvol %.1f usd(hedged-proxy)vol %.1f krw_unhedged vol %.1f mdd h %.1f u %.1f'%(corr(h,f),sd(f)*12**.5*100,sd(h)*12**.5*100,sd(u)*12**.5*100,mdd(h)*100,mdd(u)*100))
roll=[]
for i in range(36,len(rows)+1):
    w=rows[i-36:i]
    if w[0][0]>='199801': roll.append((w[-1][0],corr([r[1] for r in w],[r[2] for r in w])))
print('rolling36 n',len(roll),'min',min(roll,key=lambda r:r[1]),'max',max(roll,key=lambda r:r[1]),'positive share',sum(c>0 for _,c in roll)/len(roll),'last',roll[-1])
for y in ['200712','201212','201712','201912','202112','202312','202412','202512']:
    for k,c in roll:
        if k==y: print(y,round(c,2))
# worst 10% US months
sub=sorted([r for r in rows if r[0]>='199801'],key=lambda r:r[1]); n=len(sub)//10
w=sub[:n]
print('worst decile n',n,'avg usd %.1f fx %.1f krw %.1f fx_up_share %.2f'%(sum(r[1] for r in w)/n*100,sum(r[2] for r in w)/n*100,sum((1+r[1])*(1+r[2])-1 for r in w)/n*100,sum(r[2]>0 for r in w)/n))
