/* Reference order cancellation and finalization over the configured authenticated runtime only. */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <stdarg.h>
#include <limits.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_actor(unsigned char*,uint32_t,uint32_t*);
extern bool l400_runtime_configured(void);
extern unsigned int l400_last_cpf_code(void),l400_finish_program(void);
extern void l400_clear_status(void),l400_set_status_cpf(const char *);
#define MAX_LINES 8
#define MAX_MONEY UINT64_C(999999999999999999)
#define MAX_PRICE UINT64_C(99999999)
typedef struct {char sku[11];uint32_t qty;uint64_t price,amount;} Line;
static uint32_t invalid(const char *reason) {
 fprintf(stderr,"Order terminal rejected: %s\n",reason);
 l400_set_status_cpf("CPF0006");return 6;
}
static uint32_t command(const char *text) {
 return l400_command_buffer((const unsigned char*)text,(uint32_t)strlen(text));
}
static uint32_t sql(const char *format,...) {
 char statement[8192],escaped[16384],request[16400];va_list args;
 va_start(args,format);int n=vsnprintf(statement,sizeof statement,format,args);va_end(args);
 if(n<0||(size_t)n>=sizeof statement)return invalid("SQL construction bound");
 size_t used=0;
 for(int i=0;i<n;i++) {
  if(used+(statement[i]=='\''?2u:1u)>=sizeof escaped)return invalid("SQL quoting bound");
  escaped[used++]=statement[i];if(statement[i]=='\'')escaped[used++]='\'';
 }
 escaped[used]=0;n=snprintf(request,sizeof request,"RUNSQL SQL('%s')",escaped);
 if(n<0||(size_t)n>=sizeof request)return invalid("Command construction bound");
 uint32_t code=command(request);
 if(code) {
  unsigned char detail[2048];uint32_t bytes=0;
  if(!l400_result_message(detail,sizeof detail,&bytes)&&bytes<sizeof detail)
   fprintf(stderr,"Order terminal SQL CPF%04u: %.*s\n",code,(int)bytes,(const char*)detail);
 }
 return code;
}
static uint32_t field(uint32_t row,uint32_t column,char *buffer,uint32_t capacity) {
 uint32_t length=0;return l400_result_cstring(0,row,column,(unsigned char*)buffer,capacity,&length);
}
static bool one(const char *wanted) {
 char value[64],extra[64];
 return !field(0,0,value,sizeof value)&&!strcmp(value,wanted)&&field(1,0,extra,sizeof extra)==2;
}
static bool identifier(const char *s) {
 size_t n=strlen(s);if(!n||n>10)return false;
 for(size_t i=0;i<n;i++)if(!((s[i]>='A'&&s[i]<='Z')||(s[i]>='0'&&s[i]<='9')||s[i]=='_'))return false;
 return true;
}
static bool argument(const char *s,char *out,size_t capacity) {
 if(!s)return false;
 size_t n=0;while(n<=2000&&s[n])n++;
 if(n>2000)return false;
 while(n&&s[n-1]==' ')n--;
 if(!n||n>=capacity)return false;
 memcpy(out,s,n);out[n]=0;return true;
}
static bool integer(const char *s,uint32_t maximum,uint32_t *out) {
 if(!*s||(s[0]=='0'&&s[1]))return false;
 uint64_t n=0;
 for(size_t i=0;s[i];i++) {
  if(s[i]<'0'||s[i]>'9'||i>=10)return false;
  n=n*10+(unsigned)(s[i]-'0');if(n>maximum)return false;
 }
 *out=(uint32_t)n;return true;
}
static bool money(const char *s,uint64_t maximum,uint64_t *out) {
 const char *dot=strchr(s,'.');
 if(!dot||dot==s||strlen(dot+1)!=2||(s[0]=='0'&&dot!=s+1))return false;
 uint64_t n=0;
 for(const char *p=s;*p;p++) {
  if(p==dot)continue;
  if(*p<'0'||*p>'9'||n>(maximum-(unsigned)(*p-'0'))/10)return false;
  n=n*10+(unsigned)(*p-'0');
 }
 *out=n;return true;
}
static void abort_owned(bool *owned) {
 uint32_t code=l400_last_cpf_code();char cpf[32];*owned=false;
 l400_clear_status();
 if(command("ROLLBACK"))fprintf(stderr,"Order terminal rollback unconfirmed; inspect before explicit repair\n");
 (void)snprintf(cpf,sizeof cpf,"CPF%04u",code?code:9898);l400_set_status_cpf(cpf);
}

/* REPORT is a close with a durable publication request. The queue ID, real
   job actor and exact business snapshot are fixed BEFORE the SQL commit.
   No user-supplied report text, current prices or second stock debit. */
typedef struct {
 char actor[65],queue[129],text[2049],receipt[21];
} Report;
static bool output_id(const char *s) {
 return *s && strspn(s,"0123456789abcdefABCDEF-")==strlen(s);
}
static bool number(const char *s) {
 return *s && *s!='0' && strspn(s,"0123456789")==strlen(s);
}
static uint32_t prepare_report(Report *r) {
 uint32_t n=0;
 if(command("DSPOUTQ OUTQ(ORDAPP/ORDOUT)"))return l400_last_cpf_code();
 if(field(0,1,r->queue,sizeof r->queue)||!output_id(r->queue)||
    l400_result_actor((unsigned char*)r->actor,sizeof r->actor-1,&n)||!n||n>=sizeof r->actor)
  return invalid("Missing output queue identity or authenticated actor");
 r->actor[n]=0;
 if(strspn(r->actor,"0123456789:ABCDEFGHIJKLMNOPQRSTUVWXYZ_.$#@-")!=n)
  return invalid("Unsupported report actor");
 return 0;
}
static bool append(Report *r,const char *format,...) {
 size_t start=strlen(r->text),left=sizeof r->text-start;
 va_list args;va_start(args,format);
 int n=vsnprintf(r->text+start,left,format,args);
 va_end(args);return n>=0&&(size_t)n<left;
}
static uint32_t capture_report(Report *r,const char *oid,uint32_t revision,const char *cid,
                               const Line *lines,int count,uint64_t net,bool replay) {
 if(!append(r,"ORDER %s REV %u CUSTOMER %s\n",oid,revision,cid))return invalid("Header too large");
 for(int i=0;i<count;i++) {
  const Line *l=&lines[i];
  if(!append(r,"ITEM %s QTY %u PRICE %llu.%02llu NET %llu.%02llu\n",l->sku,l->qty,
     (unsigned long long)(l->price/100),(unsigned long long)(l->price%100),
     (unsigned long long)(l->amount/100),(unsigned long long)(l->amount%100)))
   return invalid("Line too large");
 }
 if(!append(r,"LINES %d NET %llu.%02llu\n",count,(unsigned long long)(net/100),
            (unsigned long long)(net%100)))return invalid("Total too large");
 if(!replay) {
  if(sql("INSERT INTO ordapp.ordprint(oid,rev,origin,queueid,payload,receipt) VALUES('%s',%u,'%s','%s','%s','') RETURNING oid",
         oid,revision,r->actor,r->queue,r->text))return l400_last_cpf_code();
  if(!one(oid))return invalid("Missing report reservation");
 } else {
  char saved[2049];
  if(sql("SELECT oid,payload,receipt FROM ordapp.ordprint WHERE oid='%s' AND rev=%u AND origin='%s' AND queueid='%s' FOR UPDATE",
         oid,revision,r->actor,r->queue))return l400_last_cpf_code();
  if(!one(oid)||field(0,1,saved,sizeof saved)||strcmp(saved,r->text)||
     field(0,2,r->receipt,sizeof r->receipt)||(r->receipt[0]&&!number(r->receipt)))
   return invalid("Report receipt, actor, queue or original lines do not match");
 }
 return 0;
}
static uint32_t publish_report(Report *r,const char *oid,uint32_t rev) {
 char request[2560],state[32],value[2049];
 if(r->receipt[0]) {
  /* A retained number is never replaced, even after deletion or a move. */
  snprintf(request,sizeof request,"DSPSPLF SPLF(%s) OUTQID(%s) KEY(ordapp-%s-%u)",
           r->receipt,r->queue,oid,rev);
  if(command(request))return l400_last_cpf_code();
  if(field(0,1,value,sizeof value)||strcmp(value,r->text)||field(0,3,state,sizeof state))
   return invalid("Stored output differs from the recorded order");
 } else {
  int n=snprintf(request,sizeof request,
    "L400SPOOL OUTQ(ORDAPP/ORDOUT) OUTQID(%s) KEY(ordapp-%s-%u) NAME(ORDCLOSE) TEXT('%s')",
    r->queue,oid,rev,r->text);
  if(n<0||(size_t)n>=sizeof request)return invalid("Report request bound");
  if(command(request))return l400_last_cpf_code();
  if(field(0,0,r->receipt,sizeof r->receipt)||!number(r->receipt)||
     field(0,7,value,sizeof value)||strcmp(value,r->queue)||field(0,8,state,sizeof state))
   return invalid("Spool admission unconfirmed. Inspect the original output queue");
 }
 if(strcmp(state,"Ready")&&strcmp(state,"Held")&&strcmp(state,"Delivered"))
  return invalid("Report was cancelled or needs operator review");
 if(sql("UPDATE ordapp.ordprint SET receipt='%s' WHERE oid='%s' AND rev=%u AND origin='%s' AND queueid='%s' AND payload='%s' AND receipt='' RETURNING oid",
        r->receipt,oid,rev,r->actor,r->queue,r->text))return l400_last_cpf_code();
 if(!one(oid)) {
  /* Includes a competing retry that has already recorded the same number. */
  if(sql("SELECT oid FROM ordapp.ordprint WHERE oid='%s' AND rev=%u AND origin='%s' AND queueid='%s' AND payload='%s' AND receipt='%s'",
         oid,rev,r->actor,r->queue,r->text,r->receipt))return l400_last_cpf_code();
  if(!one(oid))return invalid("Unconfirmed report receipt. Inspect the close ledger");
 }
 printf("ORDER_REPORT_RECEIPT OID(%s) REV(%u) SPLF(%s)\n",oid,rev,r->receipt);
 return 0;
}

int main(int argc,char **argv) {
 bool owned=false,cancel=false,replay=false;char action[7],oid[11],base_text[11],cid[11],state[9],value[64],extra[64];
 uint32_t expected=0,revision=0,count=0,history=0;uint64_t net=0,sum=0;
 Line lines[MAX_LINES]={0};int seen=0;
 Report report={0};
 if(argc!=4||!argument(argv[1],action,sizeof action)||(strcmp(action,"CANCEL")&&strcmp(action,"CLOSE")&&strcmp(action,"REPORT"))||
    !argument(argv[2],oid,sizeof oid)||!identifier(oid)||
    !argument(argv[3],base_text,sizeof base_text)||!integer(base_text,INT_MAX-1,&expected)||!expected) {
  invalid("CANCEL/CLOSE/REPORT OID and positive expected OPEN revision required");goto finished;
 }
 bool print=!strcmp(action,"REPORT");
 if(print)strcpy(action,"CLOSE");
 cancel=!strcmp(action,"CANCEL");const char *terminal=cancel?"CANCELED":"CLOSED";
 if(!l400_runtime_configured()){invalid("Authenticated configured runtime required; no local fallback");goto finished;}
 if(print&&prepare_report(&report))goto finished;
 if(command("STRCMTCTL"))goto finished;
 owned=true;
 if(sql("SELECT cid,rev,net,lines,state FROM ordapp.ordhdr WHERE oid='%s' FOR UPDATE",oid))goto failed;
 if(field(0,0,cid,sizeof cid)||!identifier(cid)||field(1,0,extra,sizeof extra)!=2||
    field(0,1,value,sizeof value)||!integer(value,INT_MAX,&revision)||!revision||
    field(0,2,value,sizeof value)||!money(value,MAX_MONEY,&net)||
    field(0,3,value,sizeof value)||!integer(value,MAX_LINES,&count)||!count||
    field(0,4,state,sizeof state)) {invalid("Missing or invalid header");goto failed;}
 if(!strcmp(state,"OPEN")) {
  if(revision!=expected){invalid("OPEN revision conflict");goto failed;}
 } else if(!strcmp(state,terminal)&&revision==expected+1)replay=true;
 else {invalid("Terminal state/action/revision conflict; no reopen or opposite action");goto failed;}
 if(sql("SELECT sku,qty,price,amount FROM ordapp.ordline WHERE oid='%s' ORDER BY sku COLLATE \"C\" LIMIT 9 FOR UPDATE",oid))goto failed;
 for(int i=0;i<=MAX_LINES;i++) {
  uint32_t status=field((uint32_t)i,0,value,sizeof value);if(status==2)break;
  if(status||i==MAX_LINES||!identifier(value)||(i&&strcmp(lines[i-1].sku,value)>=0)) {invalid("Invalid or oversized historical detail");goto failed;}
  strcpy(lines[i].sku,value);
  if(field((uint32_t)i,1,value,sizeof value)||!integer(value,INT_MAX,&lines[i].qty)||!lines[i].qty||
     field((uint32_t)i,2,value,sizeof value)||!money(value,MAX_PRICE,&lines[i].price)||
     field((uint32_t)i,3,value,sizeof value)||!money(value,MAX_MONEY,&lines[i].amount)||
     lines[i].price*lines[i].qty!=lines[i].amount||sum>MAX_MONEY-lines[i].amount) {
   invalid("Historical detail quantities/amounts inconsistent");goto failed;
  }
  sum+=lines[i].amount;seen++;
 }
 if(seen!=(int)count||sum!=net){invalid("Header/detail snapshot inconsistent");goto failed;}
 if(sql("SELECT action,base,rev,cid,net,lines FROM ordapp.ordend WHERE oid='%s' FOR UPDATE",oid))goto failed;
 if(replay) {
  uint32_t base=0,final=0,record_count=0;uint64_t record_net=0;
  if(!one(action)||field(0,1,value,sizeof value)||!integer(value,INT_MAX,&base)||base!=expected||
     field(0,2,value,sizeof value)||!integer(value,INT_MAX,&final)||final!=revision||
     field(0,3,value,sizeof value)||strcmp(value,cid)||field(0,4,value,sizeof value)||!money(value,MAX_MONEY,&record_net)||record_net!=net||
     field(0,5,value,sizeof value)||!integer(value,MAX_LINES,&record_count)||record_count!=count) {
   invalid("Terminal receipt missing or changed; no inferred success");goto failed;
  }
 } else if(field(0,0,value,sizeof value)!=2){invalid("OPEN order has retained terminal receipt; inspect");goto failed;}
 if(sql("SELECT COALESCE(max(rev),0)::text FROM ordapp.ordmove WHERE oid='%s'",oid))goto failed;
 if(field(0,0,value,sizeof value)||!integer(value,INT_MAX,&history)||!history||field(1,0,extra,sizeof extra)!=2||
    (replay&&cancel?history!=revision:history>expected)) {invalid("Movement history outside expected revision");goto failed;}
 if(replay) {
  if(sql("SELECT sku,oldq,newq,delta,balance FROM ordapp.ordmove WHERE oid='%s' AND rev=%u ORDER BY sku COLLATE \"C\" LIMIT 9",oid,revision))goto failed;
  if(cancel) {
   for(int i=0;i<seen;i++) {
    uint32_t oldq=0,newq=0,delta=0,balance=0;
    if(field((uint32_t)i,0,value,sizeof value)||strcmp(value,lines[i].sku)||
       field((uint32_t)i,1,value,sizeof value)||!integer(value,INT_MAX,&oldq)||oldq!=lines[i].qty||
       field((uint32_t)i,2,value,sizeof value)||!integer(value,INT_MAX,&newq)||newq||
       field((uint32_t)i,3,value,sizeof value)||!integer(value,INT_MAX,&delta)||delta!=oldq||
       field((uint32_t)i,4,value,sizeof value)||!integer(value,INT_MAX,&balance)||balance<delta) {
     invalid("Retained cancellation movements missing or changed");goto failed;
    }
   }
  }
  if(field(cancel?(uint32_t)seen:0,0,value,sizeof value)!=2){invalid("Unexpected terminal movements");goto failed;}
 } else {
  char net_text[32];(void)snprintf(net_text,sizeof net_text,"%llu.%02llu",(unsigned long long)(net/100),(unsigned long long)(net%100));
  if(sql("INSERT INTO ordapp.ordend(oid,action,base,rev,cid,net,lines) VALUES('%s','%s',%u,%u,'%s',%s,%u) RETURNING oid",oid,action,expected,expected+1,cid,net_text,count))goto failed;
  if(!one(oid)){invalid("Terminal receipt admission failed");goto failed;}
 }
 /* No masters lookup/repricing: inactive masters cannot prevent releasing an
    accepted order. All quantities/prices below are its retained exact snapshot. */
 for(int i=0;i<seen;i++) {
  uint32_t balance=0;
  if(cancel&&!replay) {
   if(sql("UPDATE ordapp.stock SET qty=qty+%u WHERE sku='%s' AND qty>=0 AND qty<=%u RETURNING sku,qty",lines[i].qty,lines[i].sku,INT_MAX-lines[i].qty))goto failed;
  } else if(sql("SELECT sku,qty FROM ordapp.stock WHERE sku='%s' FOR SHARE",lines[i].sku))goto failed;
  if(!one(lines[i].sku)||field(0,1,value,sizeof value)||!integer(value,INT_MAX,&balance)||
     (cancel&&!replay&&balance<lines[i].qty)){invalid("Stock missing or outside INT bounds");goto failed;}
  if(cancel&&!replay) {
   if(sql("INSERT INTO ordapp.ordmove(oid,rev,sku,oldq,newq,delta,balance) VALUES('%s',%u,'%s',%u,0,%u,%u) RETURNING sku",oid,expected+1,lines[i].sku,lines[i].qty,lines[i].qty,balance))goto failed;
   if(!one(lines[i].sku)){invalid("Cancellation movement admission failed");goto failed;}
  }
 }
 if(!replay) {
  if(sql("UPDATE ordapp.ordhdr SET state='%s',rev=%u WHERE oid='%s' AND rev=%u AND state='OPEN' RETURNING oid",terminal,expected+1,oid,expected))goto failed;
  if(!one(oid)){invalid("Terminal header admission failed");goto failed;}
 }
 if(print&&capture_report(&report,oid,expected+1,cid,lines,seen,net,replay))goto failed;
 owned=false;
 if(command("COMMIT")) {
  fprintf(stderr,"Order terminal COMMIT unconfirmed OID(%s) ACTION(%s) BASE(%u); inspect receipt/header/detail/movements before explicit retry\n",oid,action,expected);goto finished;
 }
 printf("ORDER_TERMINAL OID(%s) ACTION(%s) BASE(%u) REV(%u) REPLAY(%s)\n",oid,action,expected,expected+1,replay?"YES":"NO");
 if(print&&publish_report(&report,oid,expected+1))
  fprintf(stderr,"OID(%s) closed. Inspect ORDPRINT and ORDOUT before an explicit retry\n",oid);
 goto finished;
failed:
 if(owned)abort_owned(&owned);
finished:
 return (int)l400_finish_program();
}
