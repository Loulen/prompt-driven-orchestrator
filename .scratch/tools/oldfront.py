"""oldfront.py <regex on path> [from:to] : the deleted workspace tests of #1199, without imports, mocks and blank lines."""
import re,subprocess,sys
files=subprocess.run("git -C core diff --name-only --diff-filter=D 6e2e170f..HEAD",shell=True,capture_output=True,text=True).stdout.split()
a,b=(int(x) for x in sys.argv[2].split(':')) if len(sys.argv)>2 else (0,10**9)
out=''
for f in files:
    if not re.search(sys.argv[1],f): continue
    s=subprocess.run(['git','-C','core','show','6e2e170f:'+f],capture_output=True,text=True).stdout
    s=re.sub(r'^import [\s\S]*?;\n','',s,flags=re.M)
    s=re.sub(r'/\*[\s\S]*?\*/','',s)
    s='\n'.join(re.sub(r'\s+',' ',l).strip() for l in s.split('\n') if l.strip() and l.strip() not in('});','}','},',');','});','await act(async () => {','])','};'))
    out+='#### '+f+'\n'+s+'\n'
print(out[a:b]); print('total',len(out))
