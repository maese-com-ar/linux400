/* Reference order entry over the configured authenticated runtime only. */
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
#define MAX_LINES 8
#define MAX_MONEY UINT64_C(999999999999999999)
#define MAX_PRICE UINT64_C(99999999)
typedef struct {char sku[11];uint32_t qty;uint64_t price,amount,quoted_price;bool quoted;} Line;
typedef struct {char sku[11];uint32_t old_qty,new_qty,balance;} Change;
static uint32_t invalid(const char *reason) {
 fprintf(stderr,"Order entry rejected: %s\n",reason);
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
   fprintf(stderr,"Order entry SQL CPF%04u: %.*s\n",code,(int)bytes,(const char*)detail);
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
static bool items(char *text,Line lines[MAX_LINES],int *count) {
 char *next=text;*count=0;
 while(*next) {
  if(*count==MAX_LINES)return false;
  char *end=strchr(next,',');if(end)*end=0;
  char *colon=strchr(next,':');if(!colon||strchr(colon+1,':'))return false;
  *colon=0;Line *line=&lines[*count];
  /* A display order binds the exact price seen at confirmation. Compare it
     under the same row lock as the debit, never trust it as the sale price. */
  char *quote=strchr(colon+1,'@');
  if(quote) {
   *quote=0;
   if(!money(quote+1,MAX_PRICE,&line->quoted_price))return false;
   line->quoted=true;
  }
  if(!identifier(next)||!integer(colon+1,INT_MAX,&line->qty)||!line->qty)return false;
  strcpy(line->sku,next);
  for(int i=0;i<*count;i++)if(!strcmp(lines[i].sku,next))return false;
  (*count)++;
  if(!end)break;
  next=end+1;if(!*next)return false;
 }
 for(int i=0;i<*count;i++)for(int j=i+1;j<*count;j++)if(strcmp(lines[i].sku,lines[j].sku)>0) {
  Line swap=lines[i];lines[i]=lines[j];lines[j]=swap;
 }
 return *count>0;
}
static void abort_owned(bool *owned) {
 uint32_t code=l400_last_cpf_code();char cpf[32];*owned=false;
 l400_clear_status();
 if(command("ROLLBACK"))fprintf(stderr,"Order entry rollback unconfirmed; inspect before explicit repair\n");
 (void)snprintf(cpf,sizeof cpf,"CPF%04u",code?code:9898);l400_set_status_cpf(cpf);
}
int main(int argc,char **argv) {
 bool owned=false,exists=false;char oid[11],cid[11],rev_text[11],input[256],value[64],extra[64];
 uint32_t expected=0,old_count=0,history_revision=0;uint64_t old_net=0,old_sum=0,total=0;
 Line fresh[MAX_LINES]={0},old[MAX_LINES]={0};int count=0,previous=0;
 Change changes[MAX_LINES*2]={0};int change_count=0;
 if(argc!=5||!argument(argv[1],oid,sizeof oid)||!identifier(oid)||
    !argument(argv[2],cid,sizeof cid)||!identifier(cid)||
    !argument(argv[3],rev_text,sizeof rev_text)||!integer(rev_text,INT_MAX-1,&expected)||
    !argument(argv[4],input,sizeof input)||!items(input,fresh,&count)) {
  invalid("OID CID REV and 1..8 distinct SKU:quantity or SKU:quantity@price entries required");goto finished;
 }
 if(!l400_runtime_configured()){invalid("Authenticated configured runtime required; no local fallback");goto finished;}
 if(command("STRCMTCTL"))goto finished;
 owned=true;
 if(sql("SELECT cid,rev,net,lines,state FROM ordapp.ordhdr WHERE oid='%s' FOR UPDATE",oid))goto failed;
 uint32_t status=field(0,0,value,sizeof value);
 if(status==0) {
  exists=true;uint32_t revision=0;
  if(!expected||!identifier(value)||field(1,0,extra,sizeof extra)!=2||
     field(0,1,value,sizeof value)||!integer(value,INT_MAX,&revision)||revision!=expected||
     field(0,2,value,sizeof value)||!money(value,MAX_MONEY,&old_net)||
     field(0,3,value,sizeof value)||!integer(value,MAX_LINES,&old_count)||!old_count||
     field(0,4,value,sizeof value)||strcmp(value,"OPEN")) {
   invalid("Revision conflict or invalid existing header");goto failed;
  }
 } else if(status!=2||expected) {invalid("Expected existing order is absent or invalid");goto failed;}
 if(sql("SELECT sku,qty,price,amount FROM ordapp.ordline WHERE oid='%s' ORDER BY sku COLLATE \"C\" LIMIT 9 FOR UPDATE",oid))goto failed;
 for(int i=0;i<=MAX_LINES;i++) {
  status=field((uint32_t)i,0,value,sizeof value);
  if(status==2)break;
  if(status||i==MAX_LINES||!identifier(value)||(i&&strcmp(old[i-1].sku,value)>=0)) {
   invalid("Invalid or oversized existing detail");goto failed;
  }
  strcpy(old[i].sku,value);
  if(field((uint32_t)i,1,value,sizeof value)||!integer(value,INT_MAX,&old[i].qty)||!old[i].qty||
     field((uint32_t)i,2,value,sizeof value)||!money(value,MAX_PRICE,&old[i].price)||
     field((uint32_t)i,3,value,sizeof value)||!money(value,MAX_MONEY,&old[i].amount)||
     old[i].amount!=old[i].price*old[i].qty||old_sum>MAX_MONEY-old[i].amount) {
   invalid("Existing detail amount/quantity is inconsistent");goto failed;
  }
  old_sum+=old[i].amount;previous++;
 }
 if((exists&&(previous!=(int)old_count||old_sum!=old_net))||(!exists&&previous)) {
  invalid("Header/detail snapshot is inconsistent");goto failed;
 }
 if(sql("SELECT COALESCE(max(rev),0)::text FROM ordapp.ordmove WHERE oid='%s'",oid))goto failed;
 if(field(0,0,value,sizeof value)||!integer(value,INT_MAX,&history_revision)||field(1,0,extra,sizeof extra)!=2||
    (!exists&&history_revision)||(exists&&(!history_revision||history_revision>expected))) {
  invalid("Movement history is inconsistent; order identifiers cannot be reused");goto failed;
 }
 if(sql("SELECT cid,active FROM ordapp.customer WHERE cid='%s' FOR SHARE",cid))goto failed;
 if(!one(cid)||field(0,1,value,sizeof value)||strcmp(value,"Y")) {invalid("Active customer required");goto failed;}
 for(int i=0;i<count;i++) {
  if(sql("SELECT sku,price,active FROM ordapp.articles WHERE sku='%s' FOR SHARE",fresh[i].sku))goto failed;
  if(!one(fresh[i].sku)||field(0,1,value,sizeof value)||!money(value,MAX_PRICE,&fresh[i].price)||
     field(0,2,value,sizeof value)||strcmp(value,"Y")) {invalid("Active article and exact price required");goto failed;}
  if(fresh[i].quoted&&fresh[i].quoted_price!=fresh[i].price) {
   invalid("Article price changed. Review the order with current prices");goto failed;
  }
  fresh[i].amount=fresh[i].price*fresh[i].qty;
  if(fresh[i].amount>MAX_MONEY||total>MAX_MONEY-fresh[i].amount) {invalid("Order net exceeds DEC18:2");goto failed;}
  total+=fresh[i].amount;
 }
 uint32_t revision=expected+1;
 if(!exists) {
  if(sql("INSERT INTO ordapp.ordhdr(oid,cid,rev,net,lines,state) VALUES('%s','%s',1,0.00,0,'OPEN') RETURNING oid",oid,cid))goto failed;
  if(!one(oid)){invalid("New header was not admitted exactly once");goto failed;}
 }
 for(int i=0;i<previous;i++) {
  strcpy(changes[change_count].sku,old[i].sku);changes[change_count++].old_qty=old[i].qty;
 }
 for(int i=0;i<count;i++) {
  int j=0;for(;j<change_count;j++)if(!strcmp(changes[j].sku,fresh[i].sku))break;
  if(j==change_count){strcpy(changes[change_count++].sku,fresh[i].sku);}
  changes[j].new_qty=fresh[i].qty;
 }
 for(int i=0;i<change_count;i++)for(int j=i+1;j<change_count;j++)if(strcmp(changes[i].sku,changes[j].sku)>0) {
  Change swap=changes[i];changes[i]=changes[j];changes[j]=swap;
 }
 for(int i=0;i<change_count;i++) {
  Change *c=&changes[i];int64_t delta=(int64_t)c->old_qty-(int64_t)c->new_qty;
  uint32_t lower=delta<0?(uint32_t)-delta:0,upper=delta>0?INT_MAX-(uint32_t)delta:INT_MAX;
  if(sql("UPDATE ordapp.stock SET qty=qty+(%lld) WHERE sku='%s' AND qty>=%u AND qty<=%u RETURNING sku,qty",(long long)delta,c->sku,lower,upper))goto failed;
  if(!one(c->sku)||field(0,1,value,sizeof value)||!integer(value,INT_MAX,&c->balance)) {
   invalid("Stock missing, insufficient or outside INT bounds");goto failed;
  }
  if(delta) {
   if(sql("INSERT INTO ordapp.ordmove(oid,rev,sku,oldq,newq,delta,balance) VALUES('%s',%u,'%s',%u,%u,%lld,%u) RETURNING sku",oid,revision,c->sku,c->old_qty,c->new_qty,(long long)delta,c->balance))goto failed;
   if(!one(c->sku)){invalid("Movement admission failed");goto failed;}
  }
 }
 if(sql("DELETE FROM ordapp.ordline WHERE oid='%s' RETURNING sku",oid))goto failed;
 bool deleted[MAX_LINES]={0};int removed=0;
 for(int i=0;i<=MAX_LINES;i++) {
  status=field((uint32_t)i,0,value,sizeof value);if(status==2)break;
  if(status||i>=previous){invalid("Detail changed before replacement");goto failed;}
  int j=0;for(;j<previous;j++)if(!strcmp(value,old[j].sku))break;
  if(j==previous||deleted[j]){invalid("Unexpected deleted detail");goto failed;}
  deleted[j]=true;removed++;
 }
 if(removed!=previous){invalid("Expected detail disappeared");goto failed;}
 for(int i=0;i<count;i++) {
  char price[32],amount[32];amount_text(fresh[i].price,price);amount_text(fresh[i].amount,amount);
  if(sql("INSERT INTO ordapp.ordline(oid,sku,qty,price,amount) VALUES('%s','%s',%u,%s,%s) RETURNING sku",oid,fresh[i].sku,fresh[i].qty,price,amount))goto failed;
  if(!one(fresh[i].sku)){invalid("New detail admission failed");goto failed;}
 }
 char net[32];amount_text(total,net);
 if(sql("UPDATE ordapp.ordhdr SET cid='%s',rev=%u,net=%s,lines=%d WHERE oid='%s' AND rev=%u RETURNING oid",cid,revision,net,count,oid,exists?expected:1))goto failed;
 if(!one(oid)){invalid("Header revision changed before commit");goto failed;}
 /* A lost COMMIT response is uncertain: never rollback/retry that decision. */
 owned=false;
 if(command("COMMIT")) {
  fprintf(stderr,"Order entry COMMIT unconfirmed OID(%s); inspect header, detail, stock and movements before explicit retry\n",oid);goto finished;
 }
 printf("ORDER_ENTRY_COMMITTED OID(%s) REV(%u) NET(%s) LINES(%d)\n",oid,revision,net,count);
 goto finished;
failed:
 if(owned)abort_owned(&owned);
finished:
 return (int)l400_finish_program();
}
