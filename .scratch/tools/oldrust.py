"""oldrust.py <file under core> [from:to] [n] : the tests of main that #1199 no longer has under the same text, without their scaffolding."""
import re,subprocess,sys
f=sys.argv[1]; a,b=(int(x) for x in sys.argv[2].split(':')) if len(sys.argv)>2 else (0,9999); lim=int(sys.argv[3]) if len(sys.argv)>3 else 3000
old=subprocess.run(['git','-C','core','show',f'6e2e170f:{f}'],capture_output=True,text=True).stdout; new=open('core/'+f).read()
RX=re.compile(r'\n([ \t]*)(?:pub )?(?:async )?fn (\w+)\(\) ?(?:-> [^{]*)?\{')
def tests(s):
    d={}
    for m in RX.finditer(s):
        if '#[test]' not in s[max(0,m.start()-300):m.start()].rsplit('}',1)[-1] and 'tokio::test' not in s[max(0,m.start()-300):m.start()].rsplit('}',1)[-1]: continue
        i=m.end(); j=s.index('\n'+m[1]+'}',i-1) if '\n'+m[1]+'}' in s[i-1:] else i; d[m[2]]=s[i:j]
    return d
o,n=tests(old),tests(new); gone=[t for t in o if n.get(t)!=o[t]]
print(len(o),'old',len(n),'new',len(gone),'gone or changed')
for t in gone[a:b]:
    body=re.sub(r'\n[ \t]*','\n',o[t]).strip(); print('*',t,'(changed)' if t in n else '','::',body[:lim]); print()
