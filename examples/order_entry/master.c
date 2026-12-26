/* Reference master maintenance and stock receipt over the configured authenticated runtime only. */
#include <stdint.h>
#include <stdbool.h>
#include <stdio.h>
#include <string.h>
#include <stdarg.h>
#include <limits.h>
extern uint32_t l400_command_buffer(const unsigned char *,uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
extern bool l400_runtime_configured(void);
extern unsigned int l400_last_cpf_code(void),l400_finish_program(void);
extern void l400_clear_status(void),l400_set_status_cpf(const char *);
#define MAX_PRICE UINT64_C(99999999)
static uint32_t invalid(const char *reason) {
 fprintf(stderr,"Reference masters rejected: %s\n",reason);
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
   fprintf(stderr,"Reference masters SQL CPF%04u: %.*s\n",code,(int)bytes,(const char*)detail);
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
static void amount_text(uint64_t cents,char out[32]) {
 (void)snprintf(out,32,"%llu.%02llu",(unsigned long long)(cents/100),(unsigned long long)(cents%100));
}
static void abort_owned(bool *owned) {
 uint32_t code=l400_last_cpf_code();char cpf[32];*owned=false;
 l400_clear_status();
 if(command("ROLLBACK"))fprintf(stderr,"Reference masters rollback unconfirmed; inspect before explicit repair\n");
 (void)snprintf(cpf,sizeof cpf,"CPF%04u",code?code:9898);l400_set_status_cpf(cpf);
}

static bool name_literal(const char *input,char quoted[131]) {
 char name[65];if(!argument(input,name,sizeof name))return false;
 size_t used=0;quoted[used++]='\'';
 for(size_t i=0;name[i];i++) {
  unsigned char c=(unsigned char)name[i];if(c<32||c>126)return false;
  quoted[used++]=(char)c;if(c=='\'')quoted[used++]='\'';
 }
 quoted[used++]='\'';quoted[used]=0;return true;
}
int main(int argc,char **argv) {
 bool owned=false,receipt=false,article=false;char mode[2],id[11],revision_text[11],name[131],active[2],price_text[16];
 char sku[11],quantity_text[11],value[64],extra[64];uint32_t expected=0,quantity=0,balance=0;
 uint64_t price=0;
 if(argc<2||!argument(argv[1],mode,sizeof mode)) {invalid("C/A maintenance or R receipt mode required");goto finished;}
 receipt=!strcmp(mode,"R");article=!strcmp(mode,"A");
 if(receipt) {
  if(argc!=5||!argument(argv[2],id,sizeof id)||!identifier(id)||
     !argument(argv[3],sku,sizeof sku)||!identifier(sku)||
     !argument(argv[4],quantity_text,sizeof quantity_text)||!integer(quantity_text,INT_MAX,&quantity)||!quantity) {
   invalid("Receipt requires RID SKU and positive canonical INT quantity");goto finished;
  }
 } else {
  if((!article&&strcmp(mode,"C"))||argc!=7||!argument(argv[2],id,sizeof id)||!identifier(id)||
     !argument(argv[3],revision_text,sizeof revision_text)||!integer(revision_text,INT_MAX-1,&expected)||
     !name_literal(argv[4],name)||!argument(argv[5],active,sizeof active)||(strcmp(active,"Y")&&strcmp(active,"N"))||
     !argument(argv[6],price_text,sizeof price_text)||!money(price_text,MAX_PRICE,&price)||(!article&&price)) {
   invalid("Master requires C/A ID REV printable ASCII NAME ACTIVE(Y/N) PRICE(DEC8:2; C=0.00)");goto finished;
  }
 }
 if(!l400_runtime_configured()){invalid("Authenticated configured runtime required; no local fallback");goto finished;}
 if(command("STRCMTCTL"))goto finished;
 owned=true;
 if(receipt) {
  if(sql("SELECT sku,active FROM ordapp.articles WHERE sku='%s' FOR SHARE",sku))goto failed;
  if(!one(sku)||field(0,1,value,sizeof value)||strcmp(value,"Y")){invalid("Active article required for receipt");goto failed;}
  if(sql("SELECT rid FROM ordapp.stkmove WHERE rid='%s' FOR UPDATE",id))goto failed;
  if(field(0,0,value,sizeof value)!=2){invalid("Receipt identifier exists or is invalid; inspect, never reapply");goto failed;}
  /* Unique RID serializes racing admissions before stock can change. */
  if(sql("INSERT INTO ordapp.stkmove(rid,sku,qty,balance) VALUES('%s','%s',%u,0) RETURNING rid",id,sku,quantity))goto failed;
  if(!one(id)){invalid("Receipt admission failed");goto failed;}
  if(sql("UPDATE ordapp.stock SET qty=qty+%u WHERE sku='%s' AND qty>=0 AND qty<=%u RETURNING sku,qty",quantity,sku,INT_MAX-quantity))goto failed;
  if(!one(sku)||field(0,1,value,sizeof value)||!integer(value,INT_MAX,&balance)||balance<quantity) {
   invalid("Stock absent or outside receipt INT bounds");goto failed;
  }
  if(sql("UPDATE ordapp.stkmove SET balance=%u WHERE rid='%s' AND sku='%s' AND qty=%u RETURNING rid",balance,id,sku,quantity))goto failed;
  if(!one(id)){invalid("Receipt result was not recorded exactly once");goto failed;}
 } else {
  const char *table=article?"articles":"customer",*key=article?"sku":"cid";
  if(sql("SELECT %s,rev FROM ordapp.%s WHERE %s='%s' FOR UPDATE",key,table,key,id))goto failed;
  uint32_t status=field(0,0,value,sizeof value),revision=0;
  if(expected) {
   if(status||strcmp(value,id)||field(1,0,extra,sizeof extra)!=2||field(0,1,value,sizeof value)||
      !integer(value,INT_MAX,&revision)||revision!=expected) {invalid("Master revision conflict or invalid row");goto failed;}
   if(article) {
    if(sql("SELECT sku,qty FROM ordapp.stock WHERE sku='%s' FOR SHARE",id))goto failed;
    if(!one(id)||field(0,1,value,sizeof value)||!integer(value,INT_MAX,&balance)){invalid("Existing article stock must be consistent");goto failed;}
   }
  } else if(status!=2){invalid("Master already exists or is invalid; no adoption");goto failed;}
  char amount[32];amount_text(price,amount);
  if(expected) {
   if(article) {
    if(sql("UPDATE ordapp.articles SET name=%s,active='%s',price=%s,rev=%u WHERE sku='%s' AND rev=%u RETURNING sku",name,active,amount,expected+1,id,expected))goto failed;
   } else if(sql("UPDATE ordapp.customer SET name=%s,active='%s',rev=%u WHERE cid='%s' AND rev=%u RETURNING cid",name,active,expected+1,id,expected))goto failed;
  } else {
   if(article) {
    if(sql("INSERT INTO ordapp.articles(sku,name,active,price,rev) VALUES('%s',%s,'%s',%s,1) RETURNING sku",id,name,active,amount))goto failed;
   } else if(sql("INSERT INTO ordapp.customer(cid,name,active,rev) VALUES('%s',%s,'%s',1) RETURNING cid",id,name,active))goto failed;
  }
  if(!one(id)){invalid("Master revision was not admitted exactly once");goto failed;}
  if(article&&!expected) {
   if(sql("INSERT INTO ordapp.stock(sku,qty) VALUES('%s',0) RETURNING sku",id))goto failed;
   if(!one(id)){invalid("New article stock admission failed");goto failed;}
  }
 }
 owned=false;
 if(command("COMMIT")) {
  fprintf(stderr,"Reference masters COMMIT unconfirmed MODE(%s) ID(%s); inspect before explicit repair, no retry\n",mode,id);goto finished;
 }
 if(receipt)printf("STOCK_RECEIVED RID(%s) SKU(%s) QTY(%u) BALANCE(%u)\n",id,sku,quantity,balance);
 else printf("MASTER_COMMITTED TYPE(%s) ID(%s) REV(%u)\n",mode,id,expected+1);
 goto finished;
failed:
 if(owned)abort_owned(&owned);
finished:
 return (int)l400_finish_program();
}
