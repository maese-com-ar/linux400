#!/usr/bin/env python3
"""Inventory the pinned official Code for IBM i source, without executing it.

This is source/contribution traceability, not a TypeScript interpreter, runtime
reachability proof or extension acceptance. Conditional/dynamic registrations are
kept explicitly, and every production module remains in the coverage manifest.
"""
import argparse
import collections
import hashlib
import json
import re
import subprocess
import zipfile
from pathlib import Path

COMMIT = '371833c4322563f109beb7003ad96aa32127f48f'
VERSION = '3.0.13'
VSIX_SHA256 = '3681be914274d675bc1ccf26f78b1072a1f00556bed8563fbbd14b904bec6cae'
BASE = f'https://github.com/codefori/vscode-ibmi/blob/{COMMIT}/'
CONTROL = {'if','for','while','switch','catch','return','throw','else','try'}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def line_at(text, offset):
    return text.count('\n', 0, offset) + 1


def source_ref(path, line):
    return {'path': path, 'line': line, 'url': BASE + path + f'#L{line}'}


def family(path, key=''):
    value=(path+' '+key).lower()
    for words,name in [
        (['debug','certificate'], 'debug'),
        (['terminal','5250'], 'terminal'),
        (['deploy','local/git','local/env'], 'deployment'),
        (['sourceDate'.lower(),'extendedcontent','qsysfs','member','qsys/'], 'members'),
        (['objectbrowser','library','object','objects.ts'], 'objects'),
        (['ifsbrowser','ifsfs','streamfile','ifs.'], 'ifs'),
        (['mapepire','sql','db2'], 'sql'),
        (['compile','action','diagnostic','errors','evfevent'], 'actions'),
        (['search','filter'], 'search'),
        (['password','connection','connect','login','sandbox'], 'connection'),
        (['snippet','language'], 'editor'),
        (['environment','profile','variable','config','settings'], 'configuration'),
        (['testing','/tests/'], 'developer-tests'),
    ]:
        if any(word in value for word in words):return name
    return 'client-api-ui'


DEPENDENCIES = {
    'connection':['SSH authentication/exec/shell/SFTP','IBM i/PASE bootstrap and home/temp/config semantics','Mapepire startup/SQL job'],
    'objects':['Db2 for i QSYS2/SYSTOOLS catalog services','CL commands/object types/authority','LIBL/CURLIB/IASP'],
    'members':['member: filesystem provider','QSYS.LIB physical source members/CCSID/record length','sequence/source dates/overrides and SQL aliases'],
    'ifs':['streamfile: filesystem provider','SFTP/PASE file operations','CCSID attributes/conversion/case/symlinks/authority'],
    'sql':['Mapepire2.3.5/Java and @ibm/mapepire-js0.6.1','SSH JSON-lines single mode or HTTP server mode','Db2 for i/JDBC TCP plus QSYS2/SYSTOOLS'],
    'actions':['PASE/QSH/ILE command environments and substitutions','Mapepire/QCMDEXC/joblog/spool','EVFEVENT parser/diagnostics and deployed sources'],
    'deployment':['VS Code workspace/Git/ignore rules','archive/transfer/delete semantics over SSH/SFTP','target directories/branches/compile actions'],
    'debug':['IBM.ibmidebug companion','IBM i Debug Service/Java/config/certificates','debug ports/SEP/batch/jobs/object metadata'],
    'terminal':['SSH requestShell(xterm)','PASE terminal','remote /QOpenSys/pkgs/bin/tn5250 and a real TN5250 TCP endpoint'],
    'search':['grep/pfgrep/PASE','QSYS/IFS/member data and encodings','filters/regex/results/source navigation'],
    'editor':['VS Code editor/completion/snippets','read/write remote source and diagnostics','language-extension dependencies'],
    'configuration':['VS Code settings/SecretStorage/remote config','connection profiles/LIBL/custom variables','all declared schema defaults/enums/conditional modes'],
    'client-api-ui':['VS Code APIs/views/commands/custom UI','exported CodeForIBMi API/events','target-dependent results where applicable'],
    'developer-tests':['upstream development test harness','real approved IBM-compatible target','not evidence of published-extension acceptance by itself'],
}
GAPS = {
    'connection':'TARGET_CONTRACT_ABSENT: current l400-session SSH contract rejects remote exec/SFTP; no Code for IBM i bootstrap qualified.',
    'objects':'COMPONENT_ONLY: Linux/400 object/library metadata exists; IBM i SQL services/object universe/authority contracts not implemented or qualified for this extension.',
    'members':'TARGET_CONTRACT_ABSENT: local source models are not member: provider/QSYS.LIB/EBCDIC/source-date interoperability.',
    'ifs':'COMPONENT_ONLY: Linux files/SSH TUI are not accepted SFTP/PASE/IFS/CCSID provider semantics.',
    'sql':'TARGET_CONTRACT_ABSENT: no verified Mapepire/JDBC-IBM-i/QSYS2/SYSTOOLS endpoint. PostgreSQL or Db2 LUW presence is not Db2 for i compatibility.',
    'actions':'COMPONENT_ONLY: local compilers/jobs/diagnostics exist; default ILE/PASE/QSH actions, EVFEVENT/joblog/spool via official extension unqualified.',
    'deployment':'TARGET_CONTRACT_UNQUALIFIED: no real extension Git/transfer/delete/deploy/compile acceptance.',
    'debug':'TARGET_CONTRACT_ABSENT: pure RPG debugger is not IBM.ibmidebug/IBM i Debug Service interoperability.',
    'terminal':'TARGET_CONTRACT_ABSENT: TUI via SSH is not TN5250 TCP; remote tn5250 launch path/channel also unqualified.',
    'search':'COMPONENT_ONLY: local reference/search components do not establish remote grep/pfgrep/member/IFS extension semantics.',
    'editor':'UPSTREAM_CLIENT_PRESENT_TARGET_UNVALIDATED: editor support exists upstream; no actual extension-to-linux400 result acceptance.',
    'configuration':'UPSTREAM_CLIENT_PRESENT_TARGET_UNVALIDATED: no actual configuration/profile/remote-state/authority integration accepted.',
    'client-api-ui':'UPSTREAM_CLIENT_PRESENT_TARGET_UNVALIDATED: feature supplied by official client; must work with actual linux400 target, not a mock.',
    'developer-tests':'UPSTREAM_HARNESS_ONLY: tests found statically; not executed or counted as target acceptance.',
}


def inventory(root):
    commit=subprocess.check_output(['git','rev-parse','HEAD'],cwd=root,text=True).strip()
    if commit!=COMMIT:raise ValueError(f'Reference SHA mismatch: {commit}')
    if subprocess.check_output(['git','status','--porcelain=v1','--untracked-files=all'],cwd=root,text=True):raise ValueError('Official reference working tree is not clean')
    package=json.loads((root/'package.json').read_text())
    if (package['publisher'],package['name'],package['version'])!=('halcyontechltd','code-for-ibmi',VERSION):raise ValueError('Reference package identity mismatch')
    texts={str(p.relative_to(root)):p.read_text() for p in sorted((root/'src').rglob('*.ts'))}
    features=[]; registrations=[]; native_calls=[]; exports=[]; modules=[]; schemas=[]
    counter=collections.Counter()

    def feature(kind,key,label,path,detail=None,refs=None):
        counter[kind]+=1
        fid=f'CFI-{kind.upper()}-{counter[kind]:04d}'
        group='actions' if kind=='default-action' else family(path,key)
        record={'id':fid,'kind':kind,'key':key,'label':label,'family':group,'source':refs or [source_ref(path,1)],'upstream':detail or {},'dependencies':DEPENDENCIES[group],'linux400_gap':GAPS[group],'acceptance_test':fid+'-E2E','status':'NOT_EXECUTED','required_evidence':['actual official VSIX/version/hash and VS Code host version','real linux400 endpoint/build/config and authorized synthetic fixture','trigger this exact feature through real VS Code, all declared modes/parameters/conditions','assert visible result and independent target-side state/bytes/diagnostics; include documented errors/cancel/readonly cases','no mock/static/local component test substituted for extension end-to-end acceptance']}
        features.append(record)
        return record

    contributes=package['contributes']
    for item in contributes['commands']:
        key=item['command'];refs=[]
        for path,text in texts.items():
            for m in re.finditer(re.escape(key),text):refs.append(source_ref(path,line_at(text,m.start())))
        feature('command',key,item['title'],'package.json',item,[source_ref('package.json',line_at((root/'package.json').read_text(),(root/'package.json').read_text().index('"'+key+'"'))),*refs])
    def schema_walk(value,path,pointer=''):
        if isinstance(value,dict):
            props=value.get('properties')
            if isinstance(props,dict):
                for key,spec in props.items():
                    keypath=pointer+'/properties/'+key
                    schemas.append({'document':path,'pointer':keypath,'key':key,'schema':spec})
                    feature('schema',path+'#'+keypath,key,path,{'pointer':keypath,'schema':spec})
            for key,child in value.items():schema_walk(child,path,pointer+'/'+key)
        elif isinstance(value,list):
            for i,child in enumerate(value):schema_walk(child,path,pointer+'/'+str(i))
    schema_walk(contributes.get('configuration',{}),'package.json','/contributes/configuration')
    for path in ['schemas/actions.json','schemas/settings.json']:schema_walk(json.loads((root/path).read_text()),path)
    for i,action in enumerate(contributes['configuration']['properties']['code-for-ibmi.actions']['default']):feature('default-action',str(i),action.get('name',str(i)),'package.json',action)
    for name,items in contributes.items():
        if name in ['commands','configuration']:continue
        if isinstance(items,list):
            for i,item in enumerate(items):feature('contribution',f'{name}/{i}',item.get('name',item.get('type',item.get('viewType',item.get('key',name)))) if isinstance(item,dict) else name,'package.json',{'contribution_kind':name,'value':item})
        elif isinstance(items,dict):
            for container,rows in items.items():
                if not isinstance(rows,list):rows=[rows]
                for i,item in enumerate(rows):feature('contribution',f'{name}/{container}/{i}',item.get('id',item.get('command',item.get('submenu',container))) if isinstance(item,dict) else container,'package.json',{'contribution_kind':name,'container':container,'value':item})
    literal_registered=set()
    for path,text in texts.items():
        test_only='/tests/' in path or path.startswith('src/testing/') or '.test.' in path
        modules.append({'path':path,'sha256':sha(text.encode()),'lines':len(text.splitlines()),'classification':'test-harness' if test_only else 'production-source','family':family(path),'source':source_ref(path,1)})
        for m in re.finditer(r'\b(register\w+|createTreeView|createTerminal|createTestController|onDid\w+)\s*\(',text):
            tail=text[m.end():];arg=tail.split(',',1)[0].split('\n',1)[0].strip();literal=None
            lm=re.match(r'([`\'"])(.*?)\1',tail.lstrip(),re.S)
            if lm and '${' not in lm.group(2):literal=lm.group(2)
            record={'method':m.group(1),'argument_expression':arg[:512],'literal':literal,'test_only':test_only,'source':source_ref(path,line_at(text,m.start()))}
            registrations.append(record)
            if m.group(1)=='registerCommand':
                if literal:
                    literal_registered.add(literal)
                    if literal not in {c['command'] for c in contributes['commands']}:feature('runtime-command',literal,literal,path,record,[record['source']])
                else:feature('dynamic-registration',path+':'+str(record['source']['line']),arg,path,record,[record['source']])
            else:feature('provider-event',path+':'+str(record['source']['line'])+':'+m.group(1),m.group(1),path,record,[record['source']])
        for m in re.finditer(r'\b(?:export\s+)(?:(?:default|async|abstract|declare)\s+)*(class|interface|type|enum|namespace|function|const|let)\s+([\w$]+)',text):
            record={'declaration':m.group(1),'name':m.group(2),'test_only':test_only,'source':source_ref(path,line_at(text,m.start()))};exports.append(record)
            if not test_only:feature('export',path+'::'+record['name'],record['name'],path,record,[record['source']])
        # Inventory all class-scope public members, not nested body calls. This is
        # structural declaration extraction, not an AST/reachability/ABI oracle.
        active=[]
        for number,line in enumerate(text.splitlines(),1):
            cm=re.match(r'^(\s*)(?:export\s+)?(?:default\s+)?(?:abstract\s+)?class\s+([\w$]+)',line)
            if cm:active.append((len(cm.group(1)),cm.group(2)));continue
            if active and line.strip() and len(line)-len(line.lstrip())<=active[-1][0]:active.pop()
            if not active:continue
            indent,cls=active[-1]
            mm=re.match(r'^ {'+str(indent+2)+r'}((?:(?:public|private|protected|readonly|static|async|get|set|override)\s+)*)([\w$]+)(?:\??)\s*(?:[(:=;]|<)',line)
            if mm and mm.group(2) not in CONTROL and not re.search(r'\b(private|protected)\b',mm.group(1)):
                record={'class':cls,'member':mm.group(2),'signature':line.strip()[:512],'source':source_ref(path,number),'test_only':test_only}
                if not test_only:feature('public-member',path+'::'+cls+'.'+mm.group(2),cls+'.'+mm.group(2),path,record,[record['source']])
        interfaces=[]
        for number,line in enumerate(text.splitlines(),1):
            im=re.match(r'^(\s*)(?:export\s+)?interface\s+([\w$]+)',line)
            if im:interfaces.append((len(im.group(1)),im.group(2)));continue
            if interfaces and line.strip() and len(line)-len(line.lstrip())<=interfaces[-1][0]:interfaces.pop()
            if not interfaces or test_only:continue
            indent,interface=interfaces[-1]
            fm=re.match(r'^ {'+str(indent+2)+r'}([\w$]+|[\"\'][^\"\']+[\"\'])(?:\??)\s*[:(]',line)
            if fm:feature('interface-field',path+'::'+interface+'.'+fm.group(1),interface+'.'+fm.group(1),path,{'interface':interface,'field':fm.group(1),'signature':line.strip()[:512]},[source_ref(path,number)])
        if test_only:continue
        for m in re.finditer(r'\.(runSQL|runStatements|sendCommand|sendQsh|runCommand|execCommand|exec|requestShell|putFiles|getFiles|putFile|getFile|putDirectory|getDirectory|sftp|execute)\s*\(',text):
            native_calls.append({'operation':m.group(1),'argument_preview':text[m.end():m.end()+320].strip(),'source':source_ref(path,line_at(text,m.start())),'status':'NOT_EXECUTED'})
    dynamic_expansions=[]
    compare=texts['src/commands/compare.ts']
    match=re.search(r'\.\.\.\[(.*?)\]\.map\(command => commands\.registerCommand\(`code-for-ibmi\.\$\{command\}\.short`',compare,re.S)
    if not match:raise ValueError('Pinned dynamic command registration changed')
    for name in re.findall(r'"([^"\n]+)"',match.group(1)):
        command='code-for-ibmi.'+name+'.short';dynamic_expansions.append({'command':command,'expression':'code-for-ibmi.${command}.short','source':source_ref('src/commands/compare.ts',line_at(compare,match.start()))})
    extension=texts['src/extension.ts']
    api_start=extension.rfind('\n  return {')
    api_end=extension.index('\n  };',api_start)
    public_api=[]
    for match in re.finditer(r'^    ([\w$]+)(?::[^\n]*)?,?$',extension[api_start:api_end],re.M):
        entry={'name':match.group(1),'signature':match.group().strip().rstrip(','),'source':source_ref('src/extension.ts',line_at(extension,api_start+match.start()))}
        public_api.append(entry)
        feature('extension-api',entry['name'],entry['name'],'src/extension.ts',entry,[entry['source']])
    if len(public_api)!=13:raise ValueError('Pinned activate API return shape changed; manual review required')
    commands=set(c['command'] for c in contributes['commands'])
    identifiers=collections.defaultdict(list);cl=collections.defaultdict(list);paths=collections.defaultdict(list)
    for path,text in texts.items():
        if '/tests/' in path or path.startswith('src/testing/') or '.test.' in path:continue
        for m in re.finditer(r'\b(QSYS2|SYSTOOLS|QSYS|SYSIBM|SYSIBMADM)\.([A-Z_][A-Z_0-9]*)',text,re.I):
            if m.group().upper()!='QSYS.LIB':identifiers[m.group().upper()].append(source_ref(path,line_at(text,m.start())))
        for m in re.finditer(r'\b(?:QSYS/)?(?:CRT|CHG|DLT|DSP|CPY|MOV|RNM|ADD|RMV|STR|END|SBM|OVR|CHK|RTV)[A-Z][A-Z0-9_]{2,}\b',text):cl[m.group()].append(source_ref(path,line_at(text,m.start())))
        for m in re.finditer(r'/(?:QOpenSys|QSYS\.LIB|QIBM|usr/bin|usr/sbin|bin|tmp|home|var|etc)[/\w.\-$]+',text):paths[m.group()].append(source_ref(path,line_at(text,m.start())))
    confirmed_commands=collections.defaultdict(list)
    for i,action in enumerate(contributes['configuration']['properties']['code-for-ibmi.actions']['default']):
        for command in action['command'].split('\n'):
            m=re.match(r'\s*\??(?:QSYS/)?([A-Z][A-Z0-9]+)\b',command)
            if m:confirmed_commands[m.group(1)].append({'origin':'default-action','index':i,'source':source_ref('package.json',1)})
    local_actions=texts['src/filesystems/local/LocalLanguageActions.ts']
    local_action_commands=[]
    for m in re.finditer(r'command:\s*`([^`]+)`',local_actions):
        command=m.group(1);match=re.match(r'\s*\??(?:QSYS/)?([A-Z][A-Z0-9]+)\b',command)
        record={'command_template':command,'source':source_ref('src/filesystems/local/LocalLanguageActions.ts',line_at(local_actions,m.start()))}
        local_action_commands.append(record)
        if match:confirmed_commands[match.group(1)].append(record['source'])
    for name,refs in cl.items():
        if name.startswith('QSYS/'):confirmed_commands[name.removeprefix('QSYS/')].extend(refs)
    object_types=[{'type':m.group(1),'code':m.group(2),'source':source_ref('src/api/import/Objects.ts',line_at(texts['src/api/import/Objects.ts'],m.start()))} for m in re.finditer(r'\[`(\*[A-Z0-9]+)`,\s*(0x[0-9A-Fa-f]+)\]',texts['src/api/import/Objects.ts'])]
    lock=json.loads((root/'package-lock.json').read_text());npm=[]
    for key,spec in sorted(lock.get('packages',{}).items()):
        if key and not spec.get('dev'):npm.append({'package_path':key,'version':spec.get('version'),'resolved':spec.get('resolved'),'integrity':spec.get('integrity'),'optional':spec.get('optional',False),'has_install_script':spec.get('hasInstallScript',False)})
    source_files={p:sha((root/p).read_bytes()) for p in subprocess.check_output(['git','ls-files'],cwd=root,text=True).splitlines() if (root/p).is_file()}
    counts={'features':len(features),'by_kind':dict(sorted(collections.Counter(f['kind'] for f in features).items())),'by_family':dict(sorted(collections.Counter(f['family'] for f in features).items())),'manifest_commands':len(commands),'literal_registered_commands':len(literal_registered),'manifest_without_direct_literal_registration':len(commands-literal_registered),'registration_provider_event_sites':len(registrations),'source_modules':len(modules),'production_source_modules':sum(x['classification']=='production-source' for x in modules),'native_operation_sites':len(native_calls),'sql_identifiers':len(identifiers),'CL_tokens':len(cl),'runtime_npm_lock_entries':len(npm)}
    result={'format':'L400-CODEFORI-INVENTORY1','requirement':'R16','acceptance':'A12','reference':{'repository':'https://github.com/codefori/vscode-ibmi','tag':VERSION,'commit':COMMIT,'package_id':'HalcyonTechLtd.code-for-ibmi','manifest_publisher':package['publisher'],'version':VERSION,'vsix_sha256':VSIX_SHA256,'vscode_engine':package['engines']['vscode'],'source_license':package.get('license'),'source_manifest_sha256':source_files['package.json'],'package_lock_sha256':source_files['package-lock.json']},'acceptance_policy':{'required_percent':100,'accepted_features':0,'all_statuses':'NOT_EXECUTED','conditional_features':'include full declared modes and documented parameter domains; no silent N/A, mocks or disabling a feature to remove it from denominator','inventory_is_not_acceptance':True,'row_counts_are_not_functional_percentages':True,'closure_required':'review dynamic registrations, public API semantics and external dependency reachability in actual pinned official VSIX; every feature/family remains an obligation, not a sampled subset','static_extraction_limits':'source scans enumerate declarations/call sites, not a TypeScript semantic AST or runtime proof; source hashes and unexpanded dynamic families retained for closure review'},'counts':counts,'features':features,'registrations_and_events':registrations,'manifest_without_direct_literal_registration':sorted(commands-literal_registered),'finite_dynamic_expansions':dynamic_expansions,'unresolved_manifest_command_bindings':sorted(commands-literal_registered-{x['command'] for x in dynamic_expansions}),'native_operations':native_calls,'confirmed_CL_commands':[{'command':k,'source':v,'status':'NOT_IMPLEMENTED_OR_UNQUALIFIED'} for k,v in sorted(confirmed_commands.items())],'object_type_codes':object_types,'local_language_action_commands':local_action_commands,'sql_identifiers':[{'identifier':k,'source':v,'status':'NOT_IMPLEMENTED_OR_UNQUALIFIED'} for k,v in sorted(identifiers.items())],'CL_command_tokens':[{'token':k,'source':v,'status':'NOT_IMPLEMENTED_OR_UNQUALIFIED','note':'lexical occurrence, not proof of execution or command implementation'} for k,v in sorted(cl.items())],'remote_path_observations':[{'path_or_template_prefix':k,'source':v} for k,v in sorted(paths.items())],'dependencies':{'direct_npm':package.get('dependencies',{}),'runtime_npm_locked':npm,'mandatory_extensions':package.get('extensionDependencies',[]),'optional_companion_debugger':'IBM.ibmidebug','Mapepire':{'server':'2.3.5','jar_sha256':'41b1cfa67778ac204426f1dda0b51bd3f45fe3b89c91121d968660140acc0876','source':source_ref('src/api/components/mapepire/index.ts',14),'transport_modes':['SSH exec JSON-lines single','HTTP server via @ibm/mapepire-js'],'JDBC_connect_technique':'tcp','JDBC_source':source_ref('src/api/components/mapepire/sshSqlJob.ts',112)}},'source_modules':modules,'source_file_hashes':source_files}
    result['delivery_scope']='FUTURE_OUT_OF_CURRENT_RELEASE'
    result['current_release_gate']=False
    result['scope_decision']={'date':'2026-10-23','source':'Sentinel_cbb31a827b7c819195c11dc670d389eb','instruction':'guardalo como un feature futura','future_100_percent_intent_preserved':True}
    result['extension_manifest']={key:package.get(key) for key in ['activationEvents','main','engines','extensionDependencies','contributes']}
    result['public_extension_api']=public_api
    result['upstream_license_notice']=(root/'LICENSE').read_text()
    bootstrap=texts['src/api/IBMi.ts']
    app_start=bootstrap.index('const remoteApps = [')
    app_end=bootstrap.index('\n];',app_start)
    app_groups=[]
    for match in re.finditer(r'path: `([^`]+)`.*?names: \[([^\]]+)\]',bootstrap[app_start:app_end],re.S):
        app_groups.append({'directory':match.group(1),'names':[m.group(2) for m in re.finditer(r"([`'])((?:[^`']+))\1",match.group(2))],'source':source_ref('src/api/IBMi.ts',line_at(bootstrap,app_start+match.start()))})
    if len(app_groups)!=4:raise ValueError('Pinned remote app discovery shape changed; manual review required')
    result['remote_app_discovery']=app_groups
    result['remote_feature_probe_keys']={'keys':re.findall(r"^      '?([\w.]+)'?: undefined,",bootstrap,re.M),'source':source_ref('src/api/IBMi.ts',243),'note':'discovery/probe keys, not proof all tools are installed or equivalent on Linux/400'}
    return result


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',type=Path,required=True)
    parser.add_argument('--output',type=Path,required=True)
    parser.add_argument('--matrix',type=Path,required=True)
    parser.add_argument('--vsix',type=Path,required=True)
    parser.add_argument('--check',action='store_true')
    args=parser.parse_args();data=inventory(args.source)
    if sha(args.vsix.read_bytes())!=VSIX_SHA256:raise ValueError('Official VSIX digest mismatch')
    with zipfile.ZipFile(args.vsix) as archive:
        manifest=json.loads(archive.read('extension/package.json'));source=json.loads((args.source/'package.json').read_text())
        if any(manifest.get(k)!=source.get(k) for k in ['publisher','name','version','engines','contributes']):raise ValueError('VSIX/source manifest mismatch')
        jar='extension/dist/mapepire-server-2.3.5.jar'
        if sha(archive.read(jar))!=data['dependencies']['Mapepire']['jar_sha256']:raise ValueError('Packaged Mapepire digest mismatch')
    data['reference']['published_vsix_verified']=True
    data['reference']['packaged_Mapepire_verified']=True
    if data['unresolved_manifest_command_bindings']:raise ValueError('Declared commands have untraced registration bindings')
    encoded=json.dumps(data,ensure_ascii=False,indent=2)+'\n'
    lines=['feature_id\tkind\tkey\tfamily\tacceptance_test\tstatus\tlinux400_gap\tdelivery_scope']
    for f in data['features']:lines.append('\t'.join(str(f[k]).replace('\t',' ').replace('\n',' ') for k in ['id','kind','key','family','acceptance_test','status','linux400_gap'])+'\tFUTURE_OUT_OF_CURRENT_RELEASE')
    matrix='\n'.join(lines)+'\n'
    if args.check:
        if args.output.read_text()!=encoded or args.matrix.read_text()!=matrix:raise SystemExit('Inventory differs from pinned source; regenerate/review')
    else:
        args.output.parent.mkdir(parents=True,exist_ok=True);args.output.write_text(encoded);args.matrix.write_text(matrix)
    assert len(set(f['id'] for f in data['features']))==len(data['features'])
    assert all(f['status']=='NOT_EXECUTED' for f in data['features'])
    print(json.dumps(data['counts'],indent=2))


if __name__=='__main__':main()
