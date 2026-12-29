import sys
def sub(f,*prs):
    s=open(f).read(); bad=0
    for a,b in prs:
        if s.count(a)!=1: print('NO MATCH',f,s.count(a),a[:70]); bad=1
        else: s=s.replace(a,b)
    open(f,'w').write(s)
