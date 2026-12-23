import sys,re
L=open('mut/old_graph_s.txt').read().split('\n')
lim=int(sys.argv[2]) if len(sys.argv)>2 else 900
for i,l in enumerate(L):
    if l.startswith('## ') and re.search(sys.argv[1],l): print('* '+l[3:]+' :: '+L[i+1][:lim])
