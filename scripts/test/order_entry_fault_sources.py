"""Generate test-only ABI gates; this module never compiles or runs them."""
import hashlib

def instrument(source,phase):
 if phase not in ('BEGIN','BEFORE','AFTER'):raise ValueError('Unknown gate')
 prefix='#define l400_command_buffer probe_command\n'
 suffix=r'''
#undef l400_command_buffer
#include <unistd.h>
extern uint32_t l400_command_buffer(const unsigned char*,uint32_t);
static char probe_backend[16];
static uint32_t probe_real(const char *s){
 uint32_t code=l400_command_buffer((const unsigned char*)s,(uint32_t)strlen(s));
 if(code){unsigned char detail[2048];uint32_t n=0;if(!l400_result_message(detail,sizeof detail,&n)&&n<sizeof detail)fprintf(stderr,"PROBE_RPC %u %.*s\n",code,(int)n,(const char*)detail);}
 return code;
}
static uint32_t probe_gate(const char *stage) {
 char text[192];unsigned char token[8];uint32_t n=0;
 int size=snprintf(text,sizeof text,"SNDDTAQ DTAQ(ORDPROBE/READY) MSG('%s:%lu:%lu:%s')",stage,(unsigned long)getpid(),(unsigned long)getuid(),probe_backend);
 if(size<0||(unsigned)size>=sizeof text||probe_real(text)) {
  l400_set_status_cpf("CPF9898");return 9898;
 }
 if(!strcmp(stage,"AFTER")) {
  /* End the native worker after the COMMIT response, outside an RPC.
     A lost controller cannot mistakenly let the business routine acknowledge. */
  sleep(10);
  fprintf(stderr,"PROBE_AFTER_ABORT PID(%lu)\n",(unsigned long)getpid());
  l400_set_status_cpf("CPF9898");return 9898;
 }
 if(probe_real("RCVDTAQ DTAQ(ORDPROBE/GO) WAIT(10)")||
    l400_result_message(token,sizeof token,&n)||n!=1||token[0]!='G') {
  fprintf(stderr,"PROBE_GATE_NO_TOKEN STAGE(%s) PID(%lu)\n",stage,(unsigned long)getpid());
  l400_set_status_cpf("CPF9898");return 9898;
 }
 return 0;
}
uint32_t probe_command(const unsigned char *text,uint32_t length) {
 if(length==9&&!memcmp(text,"STRCMTCTL",9)) {
  uint32_t n=0;
  if(probe_real("RUNSQL SQL('SELECT pg_backend_pid()::text')")||
     l400_result_cstring(0,0,0,(unsigned char*)probe_backend,sizeof probe_backend,&n)||!n||n>10) {
   l400_set_status_cpf("CPF9898");return 9898;
  }
  for(uint32_t i=0;i<n;i++)if(probe_backend[i]<'0'||probe_backend[i]>'9'){l400_set_status_cpf("CPF9898");return 9898;}
  if(!strcmp("@PHASE@","BEGIN")){uint32_t code=probe_gate("BEGIN");if(code)return code;}
 }
 if(length==6&&!memcmp(text,"COMMIT",6)&&!strcmp("@PHASE@","BEFORE")) {
  /* A job with pending SQL must not publish or consume a data queue entry.
     The private marker is owned by this exact backend until transaction end. */
  char cmd[256],held[4];uint32_t n=0;
  int size=snprintf(cmd,sizeof cmd,
   "RUNSQL SQL('SELECT (CASE WHEN pg_backend_pid()=%s THEN pg_try_advisory_xact_lock(%lu,%lu) ELSE false END)::int::text')",
   probe_backend,(unsigned long)getpid(),(unsigned long)getuid());
  if(size>0&&(unsigned)size<sizeof cmd&&!probe_real(cmd)&&
     !l400_result_cstring(0,0,0,(unsigned char*)held,sizeof held,&n)&&n==1&&held[0]=='1')sleep(10);
  /* On timeout, refusal or a changed backend, never forward the COMMIT. */
  fprintf(stderr,"PROBE_BEFORE_ABORT PID(%lu)\n",(unsigned long)getpid());
  l400_set_status_cpf("CPF9898");return 9898;
 }
 uint32_t code=l400_command_buffer(text,length);
 if(!code&&length==6&&!memcmp(text,"COMMIT",6)&&!strcmp("@PHASE@","AFTER"))return probe_gate("AFTER");
 return code;
}
'''.replace('@PHASE@',phase)
 result=prefix+source+suffix
 if len(result.encode())>30000:raise ValueError("Instrumented source exceeds source member bound")
 return result

def source_manifest(repository,candidate):
 """Exact candidate span and unchanged production tree, no newer-code adoption."""
 import re,subprocess
 if re.fullmatch('[0-9a-f]{40}',candidate) is None:raise ValueError('Exact candidate SHA required')
 production=['libl400','c400_compiler','cl_compiler/clc','os400-tui','Cargo.toml','Cargo.lock','examples/order_entry',':(exclude)examples/order_entry/README.md']
 subprocess.run(['git','-C',str(repository),'diff','--quiet',candidate,'--',*production],check=True)
 if subprocess.check_output(['git','-C',str(repository),'ls-files','--others','--exclude-standard','--',*production],text=True).strip():raise ValueError('Untracked production source cannot be adopted')
 result={}
 for name in ['put.c','master.c','finish.c']:
  path='examples/order_entry/'+name
  old=subprocess.check_output(['git','-C',str(repository),'show',candidate+':'+path])
  if old!=(repository/path).read_bytes():raise ValueError('Candidate business source changed')
  result[name]={'sha256':hashlib.sha256(old).hexdigest(),'source':old.decode()}
 return result

def artifacts(manifest):
 """Re-hash files actually used by the existing fixture; no secret/config files."""
 from pathlib import Path
 out={}
 for name,expected in manifest['files'].items():
  path=Path(name);h=hashlib.sha256()
  with path.open('rb') as stream:
   for chunk in iter(lambda:stream.read(1024*1024),b''):h.update(chunk)
  if h.hexdigest()!=expected:raise ValueError('Candidate artifact changed: '+path.name)
  out[name]=expected
 required={'l400-runtime','l400-bootstrap','l400cmd','l400-order-entry-demo','c400c','clc','libl400.a'}
 if len(out)!=7 or {Path(n).name for n in out}!=required:raise ValueError('Incomplete or ambiguous userspace artifact manifest')
 return out
