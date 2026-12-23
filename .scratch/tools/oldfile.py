import json,re,sys
lim=int(sys.argv[2]) if len(sys.argv)>2 else 900; a,b=(int(x) for x in sys.argv[3].split(':')) if len(sys.argv)>3 else (0,9999)
rows=[x for x in json.load(open('mut/old_graph.json')) if re.search(sys.argv[1],x['file'])]
for x in rows[a:b]: print('*',x['test'],'::',x['text'][:lim])
