import json,sys
r=json.load(open(sys.argv[1])); sh=lambda n:n.split('::')[-1]
for x in r:
    if x['state'] in('gap','none','ask'):
        m=[a.split('pdo-run/src/')[-1].replace('domain/','').replace('application/','a/')[:90] for a in x['miss']]
        print(x['state'],x['file'].split('/')[-1][:-3],x['test'],f"{len(x['miss'])}/{x['seen']}",'to',[sh(n)[:38] for n in x['to']] if isinstance(x['to'],list) else x['to'],'|',m[:2],'| by',[(sh(n)[:45],c) for n,c in x['other']])
