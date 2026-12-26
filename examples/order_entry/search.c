/* Exact-group LF lookup through the authenticated caller's native input cursor.
   No SQL fallback, transaction control, update cursor or implicit retry. */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <limits.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
extern bool l400_runtime_configured(void);
extern unsigned int l400_last_cpf_code(void),l400_finish_program(void);
extern void l400_clear_status(void),l400_set_status_cpf(const char *);
#define PAGE_MAX 20
#define CURSOR "OASEARCH"
typedef struct {char v[7][65];} Row;
static uint32_t invalid(const char *reason) {
 fprintf(stderr,"Order search rejected: %s\n",reason);l400_set_status_cpf("CPF0006");return 6;
}
static uint32_t command(const char *text) {
 uint32_t code=l400_command_buffer((const unsigned char*)text,(uint32_t)strlen(text));
 if(code) {
  unsigned char detail[2048];uint32_t n=0;
  if(!l400_result_message(detail,sizeof detail,&n)&&n<sizeof detail)
   fprintf(stderr,"Order search RPC CPF%04u: %.*s\n",code,(int)n,(const char*)detail);
 }
 return code;
}
static uint32_t field(uint32_t table,uint32_t row,uint32_t col,char *out,uint32_t cap) {
 uint32_t n=0,code=l400_result_cstring(table,row,col,(unsigned char*)out,cap,&n);
 if(!code&&(n>=cap||out[n]||strlen(out)!=n))return 3;
 return code;
}
static bool argument(const char *s,char *out,size_t cap) {
 if(!s)return false;
 size_t n=0;while(n<=2000&&s[n])n++;
 if(n>2000)return false;
 while(n&&s[n-1]==' ')n--;
 if(n>=cap)return false;
 memcpy(out,s,n);out[n]=0;return true;
}
static bool identifier(const char *s) {
 size_t n=strlen(s);if(!n||n>10)return false;
 for(size_t i=0;i<n;i++)if(!((s[i]>='A'&&s[i]<='Z')||(s[i]>='0'&&s[i]<='9')||s[i]=='_'))return false;
 return true;
}
static bool name(const char *s) {
 size_t n=strlen(s);if(!n||n>64||s[n-1]==' ')return false;
 for(size_t i=0;i<n;i++)if((unsigned char)s[i]<32||(unsigned char)s[i]>126)return false;
 return true;
}
static bool number(const char *s,uint64_t max,bool positive) {
 if(!*s||(s[0]=='0'&&s[1]))return false;
 uint64_t n=0;
 for(size_t i=0;s[i];i++) {
  if(s[i]<'0'||s[i]>'9')return false;
  unsigned digit=(unsigned)(s[i]-'0');
  if(n>max/10||(n==max/10&&digit>max%10))return false;
  n=n*10+digit;
 }
 return !positive||n>0;
}
static bool money(const char *s,uint64_t max) {
 const char *dot=strchr(s,'.');if(!dot||dot==s||strlen(dot+1)!=2||(s[0]=='0'&&dot!=s+1))return false;
 uint64_t n=0;
 for(const char *p=s;*p;p++) {
  if(p==dot)continue;
  if(*p<'0'||*p>'9'||n>(max-(unsigned)(*p-'0'))/10)return false;
  n=n*10+(unsigned)(*p-'0');
 }
 return true;
}
/* Inputs/record fields have already been restricted to printable ASCII. */
static void json_string(const char *s,char *out) {
 *out++='"';for(;*s;s++){if(*s=='"'||*s=='\\')*out++='\\';*out++=*s;}
 *out++='"';*out=0;
}
static void print_json(const char *s) {char out[131];json_string(s,out);fputs(out,stdout);}
static bool status(char out[3]) {
 char extra[65];
 if(field(0,0,0,out,3)||field(0,1,0,extra,sizeof extra)!=2||field(0,0,1,extra,sizeof extra)!=2) {
  invalid("Malformed native record status");return false;
 }
 return true;
}
static bool positioned(void) {
 char s[3],extra[65];
 if(!status(s))return false;
 if(strcmp(s,"00")||field(1,0,0,extra,sizeof extra)!=2) {
  invalid("Native positioning/close result is not empty status00");return false;
 }
 return true;
}
static bool record(Row *row,char kind,const char *key) {
 unsigned columns=kind=='C'?5u:kind=='A'?6u:7u;char extra[65];
 for(unsigned i=0;i<columns;i++)if(field(1,0,i,row->v[i],sizeof row->v[i])) {
  invalid("Missing, NULL or oversized native record field");return false;
 }
 if(field(1,1,0,extra,sizeof extra)!=2||field(1,0,columns,extra,sizeof extra)!=2||
    !number(row->v[0],INT64_MAX,true)||!identifier(row->v[1])||strcmp(row->v[2],key)) {
  invalid("Unexpected native record shape, RRN, identity or group");return false;
 }
 if(kind=='C') {
  if(!name(row->v[2])||(strcmp(row->v[3],"Y")&&strcmp(row->v[3],"N"))||!number(row->v[4],INT_MAX,true))goto bad;
 } else if(kind=='A') {
  if(!name(row->v[2])||!money(row->v[3],UINT64_C(99999999))||
     (strcmp(row->v[4],"Y")&&strcmp(row->v[4],"N"))||!number(row->v[5],INT_MAX,true))goto bad;
 } else if(!identifier(row->v[2])||!number(row->v[3],INT_MAX,true)||
           !money(row->v[4],UINT64_C(999999999999999999))||!number(row->v[5],8,true)||
           (strcmp(row->v[6],"OPEN")&&strcmp(row->v[6],"CANCELED")&&strcmp(row->v[6],"CLOSED")))goto bad;
 return true;
bad:
 invalid("Noncanonical master/order record");return false;
}
static bool close_owned(void) {
 unsigned saved=l400_last_cpf_code();char cpf[32];bool ok;
 l400_clear_status();
 ok=!command("L400RCD OP(CLOSE) ID(" CURSOR ")")&&positioned();
 if(!ok)fprintf(stderr,"Order search CLOSE unconfirmed; no retry or adoption\n");
 if(saved){(void)snprintf(cpf,sizeof cpf,"CPF%04u",saved);l400_set_status_cpf(cpf);}
 return ok;
}
int main(int argc,char **argv) {
 char type[2],key[65],after[11],limit_text[3],key_json[131],after_json[23],keys[180],quoted[360],request[512];
 bool owned=false,more=false;unsigned limit=0,count=0;Row page[PAGE_MAX+1]={0};
 if(argc!=5||!argument(argv[1],type,sizeof type)||!strchr("CAO",type[0])||!type[0]||
    !argument(argv[2],key,sizeof key)||(type[0]=='O'?!identifier(key):!name(key))||
    !argument(argv[3],after,sizeof after)||(*after&&!identifier(after))||
    !argument(argv[4],limit_text,sizeof limit_text)||!number(limit_text,PAGE_MAX,true)) {
  invalid("C/A exact NAME or O exact CID, optional AFTER ID, LIMIT1..20 required");goto finished;
 }
 for(const char *s=limit_text;*s;s++)limit=limit*10+(unsigned)(*s-'0');
 if(!l400_runtime_configured()){invalid("Authenticated configured runtime required; no local fallback");goto finished;}
 const char *file=type[0]=='C'?"CUSTNAME":type[0]=='A'?"ARTNAME":"ORDCUST";
 (void)snprintf(request,sizeof request,"L400RCD OP(OPEN) ID(" CURSOR ") FILE(ORDAPP/%s) MODE(*INPUT)",file);
 /* A failed/uncertain OPEN never authorizes closing a pre-existing caller cursor. */
 if(command(request))goto finished;
 owned=true;if(!positioned())goto failed;
 json_string(key,key_json);json_string(after,after_json);
 if(*after)(void)snprintf(keys,sizeof keys,"[%s,%s]",key_json,after_json);
 else (void)snprintf(keys,sizeof keys,"[%s]",key_json);
 size_t n=0;for(const char *s=keys;*s;s++){quoted[n++]=*s;if(*s=='\'')quoted[n++]='\'';}quoted[n]=0;
 (void)snprintf(request,sizeof request,"L400RCD OP(%s) ID(" CURSOR ") KEYS('%s')",*after?"SETGT":"SETLL",quoted);
 if(command(request)||!positioned())goto failed;
 /* READE uses the existing LF equality/ordering, including the backend collation. */
 n=0;for(const char *s=key_json;*s;s++){quoted[n++]=*s;if(*s=='\'')quoted[n++]='\'';}quoted[n]=0;
 (void)snprintf(request,sizeof request,"L400RCD OP(READE) ID(" CURSOR ") KEYS('[%s]')",quoted);
 for(unsigned i=0;i<=limit;i++) {
  char s[3],extra[65];if(command(request)||!status(s))goto failed;
  if(!strcmp(s,"10")) {
   if(field(1,0,0,extra,sizeof extra)!=2){invalid("EOF carries unexpected record data");goto failed;}
   break;
  }
  if(strcmp(s,"00")||!record(&page[i],type[0],key)){if(strcmp(s,"00"))invalid("Unexpected READE status");goto failed;}
  if(*after&&!strcmp(after,page[i].v[1])){invalid("SETGT returned its excluded identity");goto failed;}
  for(unsigned j=0;j<i;j++)if(!strcmp(page[j].v[1],page[i].v[1])){invalid("Repeated identity in LF page");goto failed;}
  if(i==limit)more=true;else count++;
 }
 owned=false;if(!close_owned())goto finished;
 /* Publish a complete bounded page only after every record and CLOSE validated. */
 for(unsigned i=0;i<count;i++) {
  const char *customer[]={"id","name","active","rev"};
  const char *article[]={"id","name","price","active","rev"};
  const char *order[]={"id","cid","rev","net","lines","state"};
  const char **fields=type[0]=='C'?customer:type[0]=='A'?article:order;
  unsigned fields_count=type[0]=='C'?4u:type[0]=='A'?5u:6u;
  fputs("ORDSEARCH_ROW {\"type\":",stdout);print_json(type);
  for(unsigned j=0;j<fields_count;j++){printf(",\"%s\":",fields[j]);print_json(page[i].v[j+1]);}puts("}");
 }
 fputs("ORDSEARCH_PAGE {\"type\":",stdout);print_json(type);fputs(",\"key\":",stdout);print_json(key);
 printf(",\"count\":%u,\"more\":%s,\"after\":",count,more?"true":"false");
 print_json(more?page[count-1].v[1]:"");puts("}");
 if(fflush(stdout)==EOF||ferror(stdout))invalid("Page output unconfirmed");
 goto finished;
failed:
 if(owned){owned=false;(void)close_owned();}
finished:
 return (int)l400_finish_program();
}
