import re,sys
t=re.sub(r'\x1b\[[0-9;]*m','',open('out.txt',encoding='utf8',errors='replace').read())
if sys.argv[1]=='check':
    b=[x for x in re.split(r'\n\s*\n',t) if re.search(r'^error',x,re.M)]
else:
    b=[n+'\n'+x[:1500] for n,x in re.findall(r'^---- (.*?) stdout ----\n(.*?)(?=^---- |^failures:)',t,re.M|re.S)]+re.findall(r'^test result.*$',t,re.M)[:3]
    if not b: b=[x for x in re.split(r'\n\s*\n',t) if re.search(r'^error',x,re.M)]
chunks=[]; cur=''
for x in b:
    x=x[:1800]
    if len(cur)+len(x)>3500: chunks.append(cur); cur=''
    cur+=x+'\n\n'
if cur: chunks.append(cur)
for c in chunks[:9]: print('::error::'+c.replace('%','%25').replace('\r','').replace('\n','%0A'))
