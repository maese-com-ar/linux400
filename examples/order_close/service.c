/* Native GnuCOBOL/C bridge for the synthetic order-close workload. */
#include <stdint.h>
#include <stdarg.h>
#include <stdio.h>
#include <string.h>
extern uint32_t l400_command_buffer(const unsigned char *, uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern uint32_t l400_result_message(unsigned char*,uint32_t,uint32_t*);
extern unsigned int l400_last_cpf_code(void), l400_finish_program(void);
extern void l400_set_status_cpf(const char *);
extern _Bool l400_runtime_configured(void);
extern void l400_clear_status(void);

/* DB is opt-in: only the configured PostgreSQL service owns these PFs. */
static int database_mode, line_count, loaded_count, transaction_owned;
static char active_batch[17];
static struct { char sku[11]; int32_t quantity; } lines[3];

static int fail(const char *cpf) { l400_set_status_cpf(cpf);return (int)l400_last_cpf_code(); }
static int token(const char *value, int32_t size, char *out, size_t capacity) {
 if(!value||size<1||size>4096)return 0;
 while(size&&value[size-1]==' ')size--;
 if(!size||(size_t)size>=capacity)return 0;
 for(int32_t i=0;i<size;i++)
  if(!((value[i]>='A'&&value[i]<='Z')||(value[i]>='0'&&value[i]<='9')||value[i]=='_'))return 0;
 memcpy(out,value,(size_t)size);out[size]=0;return 1;
}
int order_begin(const char *batch,int32_t length,const char *mode,int32_t mode_length) {
 char id[17],kind[5];
 if(l400_last_cpf_code())return (int)l400_last_cpf_code();
 if(!token(batch,length,id,sizeof id)||!token(mode,mode_length,kind,sizeof kind)||
    (strcmp(kind,"OK")&&strcmp(kind,"WAIT")&&strcmp(kind,"BAD")&&strcmp(kind,"DB")))return fail("CPF0006");
 if(transaction_owned)return fail("CPF0006");
 database_mode=!strcmp(kind,"DB");line_count=loaded_count=0;strcpy(active_batch,id);
 return 0;
}
int order_validate_line(const char *sku,int32_t length,int32_t quantity) {
 char item[11];
 if(l400_last_cpf_code())return (int)l400_last_cpf_code();
 if(!token(sku,length,item,sizeof item)||quantity<1||quantity>9999)return fail("CPF0006");
 if(database_mode) {
  if(!transaction_owned||line_count>=loaded_count||strcmp(lines[line_count].sku,item)||lines[line_count].quantity!=quantity)return fail("CPF0006");
  line_count++;
 }
 return 0;
}
int order_fail(void) {return fail("CPF0006");}

static uint32_t command_text(const char *command) {
 return l400_command_buffer((const unsigned char*)command,(uint32_t)strlen(command));
}
/* Escape SQL literals separately from the enclosing CL SQL('...') literal. */
static int literal(const char *value,size_t length,char *out,size_t capacity) {
 size_t used=0;
 for(size_t i=0;i<length;i++) {
  size_t count=value[i]=='\''?2:1;
  if(used+count>=capacity)return 0;
  out[used++]=value[i];if(count==2)out[used++]='\'';
 }
 out[used]=0;return 1;
}
static uint32_t sql(const char *format,...) {
 char statement[8192],escaped[16384],command[16400];
 va_list args;va_start(args,format);
 int n=vsnprintf(statement,sizeof statement,format,args);va_end(args);
 if(n<0||(size_t)n>=sizeof statement||!literal(statement,(size_t)n,escaped,sizeof escaped))return (uint32_t)fail("CPF0006");
 n=snprintf(command,sizeof command,"RUNSQL SQL('%s')",escaped);
 if(n<0||(size_t)n>=sizeof command)return (uint32_t)fail("CPF0006");
 uint32_t code=command_text(command);
 if(code) {
  /* Preserve bounded SQL diagnostics before an owned ROLLBACK replaces the
   * last result. Numeric CPF, transaction ownership and retry policy stay intact. */
  unsigned char detail[2048];uint32_t bytes=0;
  if(!l400_result_message(detail,sizeof detail,&bytes)&&bytes<sizeof detail)
   fprintf(stderr,"Order-close SQL CPF%04u: %.*s\n",code,(int)bytes,(const char*)detail);
  else fprintf(stderr,"Order-close SQL CPF%04u: diagnostic unavailable\n",code);
 }
 return code;
}
static int value(uint32_t column,char *out,uint32_t capacity) {
 uint32_t length=0;
 return (int)l400_result_cstring(0,0,column,(unsigned char*)out,capacity,&length);
}
/* Only called after our own successful STRCMTCTL, never for a caller's unit.
 * Roll back an acknowledged pre-commit failure; preserve its original CPF. */
static uint32_t abort_database(void) {
 uint32_t code=l400_last_cpf_code();char cpf[32];
 transaction_owned=0;loaded_count=line_count=0;
 l400_clear_status();
 if(command_text("ROLLBACK"))fprintf(stderr,"Order-close rollback unconfirmed; inspect job/database before retry\n");
 snprintf(cpf,sizeof cpf,"CPF%04u",code?code:9898);l400_set_status_cpf(cpf);
 return code?code:9898;
}
/* Convert exact SQL text to the DISPLAY layout in ORDERS, without float or
 * locale-dependent numeric conversions: ID(4), SKU(8), quantity(4), price(8). */
static int quantity_field(const char *text,int32_t *quantity) {
 size_t length=strlen(text);unsigned int number=0;
 if(!length||length>4||strspn(text,"0123456789")!=length)return 0;
 for(size_t i=0;i<length;i++)number=number*10+(unsigned int)(text[i]-'0');
 if(!number||number>9999)return 0;
 *quantity=(int32_t)number;return 1;
}
static int price_field(const char *text,char *display) {
 const char *dot=strchr(text,'.');
 if(!dot||dot==text||dot-text>6||strlen(dot+1)!=2||strspn(text,"0123456789")!=(size_t)(dot-text)||strspn(dot+1,"0123456789")!=2)return 0;
 memset(display,'0',8);memcpy(display+6-(dot-text),text,(size_t)(dot-text));memcpy(display+6,dot+1,2);return 1;
}
int order_load(const char *batch,int32_t batch_length,char *records,int32_t capacity,int32_t *count) {
 char id[17],staged[72],ids[3][5];int rows=0;
 if(l400_last_cpf_code())return (int)l400_last_cpf_code();
 if(!database_mode||transaction_owned||!records||!count||capacity!=72||
    !token(batch,batch_length,id,sizeof id)||strcmp(id,active_batch))return fail("CPF0006");
 if(!l400_runtime_configured())return fail("CPF9898");
 uint32_t code=command_text("STRCMTCTL");if(code)return (int)code;
 transaction_owned=1;
 /* One bounded snapshot of the batch. Existing input rows stay share-locked
  * through calculation, stock reservation and COMMIT. No copybook fallback. */
 if(sql("SELECT ordid,sku,quantity,price FROM orddemo.orders WHERE batch='%s' ORDER BY ordid LIMIT 4 FOR SHARE",id))return (int)abort_database();
 memset(staged,' ',sizeof staged);
 for(uint32_t row=0;row<4;row++) {
  char fields[4][64],item[9],quantity[5];uint32_t length=0;
  uint32_t status=l400_result_cstring(0,row,0,(unsigned char*)fields[0],sizeof fields[0],&length);
  if(status==2)break;
  if(status||row==3)goto invalid;
  for(uint32_t column=1;column<4;column++)
   if(l400_result_cstring(0,row,column,(unsigned char*)fields[column],sizeof fields[column],&length))goto invalid;
  if(!token(fields[0],(int32_t)strlen(fields[0]),ids[row],sizeof ids[row])||strlen(ids[row])!=strlen(fields[0])||
     !token(fields[1],(int32_t)strlen(fields[1]),item,sizeof item)||strlen(item)!=strlen(fields[1])||
     !quantity_field(fields[2],&lines[row].quantity)||!price_field(fields[3],staged+row*24+16))goto invalid;
  for(uint32_t previous=0;previous<row;previous++)if(!strcmp(ids[previous],ids[row]))goto invalid;
  memcpy(staged+row*24,ids[row],strlen(ids[row]));
  memcpy(staged+row*24+4,item,strlen(item));
  snprintf(quantity,sizeof quantity,"%04u",(unsigned int)lines[row].quantity);
  memcpy(staged+row*24+12,quantity,4);strcpy(lines[row].sku,item);rows++;
 }
 if(!rows)goto invalid;
 /* Publish caller buffers only after EVERY row has been validated. */
 memcpy(records,staged,sizeof staged);*count=rows;loaded_count=rows;return 0;
invalid:
 fail("CPF0006");return (int)abort_database();
}
static uint32_t prepare_database(const char *id,const char *payload,const char *raw,int32_t length,const char *queue_id,char *receipt) {
 char existing[2049],item[11],stored_queue[129],queue_literal[257];
 if(!transaction_owned||!loaded_count||line_count!=loaded_count||strcmp(id,active_batch))return (uint32_t)fail("CPF0006");
 if(!literal(queue_id,strlen(queue_id),queue_literal,sizeof queue_literal))return (uint32_t)fail("CPF0006");
 /* order_load owns this unit; never begin or end a caller transaction here. */
 uint32_t code;
 if(sql("SELECT payload,receipt,queueid FROM orddemo.ordclose WHERE batch='%s' FOR UPDATE",id))return abort_database();
 int found=value(0,existing,sizeof existing);
 if(found==0) {
  if(strlen(existing)!=(size_t)length||memcmp(existing,raw,(size_t)length)||value(1,receipt,32)||value(2,stored_queue,sizeof stored_queue)||strcmp(stored_queue,queue_id)||
     (receipt[0]&&(receipt[0]=='0'||strspn(receipt,"0123456789")!=strlen(receipt)))) {fail("CPF0006");return abort_database();}
 } else if(found==2) {
  /* Unique batch insertion serializes competing submissions. Any subsequent
   * shortage/SQL error rolls back BOTH this outbox and all stock changes. */
  if(sql("INSERT INTO orddemo.ordclose(batch,payload,receipt,queueid) VALUES('%s','%s','','%s')",id,payload,queue_literal))return abort_database();
  /* At most three lines. A common SKU order bounds deadlock opportunities. */
  for(int i=0;i<line_count;i++)for(int j=i+1;j<line_count;j++)if(strcmp(lines[i].sku,lines[j].sku)>0) {
   char sku[11];int32_t quantity=lines[i].quantity;strcpy(sku,lines[i].sku);
   strcpy(lines[i].sku,lines[j].sku);lines[i].quantity=lines[j].quantity;
   strcpy(lines[j].sku,sku);lines[j].quantity=quantity;
  }
  for(int i=0;i<line_count;i++) {
   if(sql("UPDATE orddemo.ordstock SET quantity=quantity-%d WHERE sku='%s' AND quantity>=%d RETURNING sku",lines[i].quantity,lines[i].sku,lines[i].quantity))return abort_database();
   if(value(0,item,sizeof item)||strcmp(item,lines[i].sku)) {fail("CPF0006");return abort_database();}
  }
  receipt[0]=0;
 } else {fail("CPF9898");return abort_database();}
 /* A lost COMMIT reply is uncertain. Do not issue rollback/retry or spool. */
 transaction_owned=0;code=command_text("COMMIT");
 if(code)fprintf(stderr,"Order-close COMMIT unconfirmed for %s; inspect ledger and stock before explicit retry\n",id);
 else {printf("ORDER_DB_COMMITTED BATCH(%s) OUTPUT(PENDING_OR_RETAINED)\n",id);fflush(stdout);}
 return code;
}
int order_publish(const char *batch,int32_t batch_length,const char *report,int32_t length) {
 char id[17],escaped[4097],command[4608],number[32],state[32],receipt[32]="",queue_id[129],queue_literal[257];uint32_t bytes=0,state_bytes=0;
 if(l400_last_cpf_code())return (int)l400_last_cpf_code();
 if(!l400_runtime_configured())return fail("CPF9898");
 if(!token(batch,batch_length,id,sizeof id)||!report||length<1||length>2048)return fail("CPF0006");
 size_t used=0;
 for(int32_t i=0;i<length;i++) {
  unsigned char c=(unsigned char)report[i];
  if(c!='\n'&&(c<32||c>126))return fail("CPF0006");
  escaped[used++]=(char)c;if(c=='\'')escaped[used++]='\'';
 }
 escaped[used]=0;
 if(database_mode) {
  if(!transaction_owned||!loaded_count||line_count!=loaded_count||strcmp(id,active_batch))return fail("CPF0006");
  uint32_t code=command_text("DSPOUTQ OUTQ(ORDDEMO/ORDOUT)");if(code)return (int)code;
  if(value(1,queue_id,sizeof queue_id)||!queue_id[0]||!literal(queue_id,strlen(queue_id),queue_literal,sizeof queue_literal))return fail("CPF9898");
  code=prepare_database(id,escaped,report,length,queue_id,receipt);if(code)return (int)code;
 }
 int n=snprintf(command,sizeof command,"L400SPOOL OUTQ(ORDDEMO/ORDOUT) NAME(ORDCLOSE) KEY(order-close-%s%s) TEXT('%s')",database_mode?"db-":"",id,escaped);
 if(n<0||(size_t)n>=sizeof command)return fail("CPF0006");
 uint32_t code;
 if(database_mode&&receipt[0]) {
  /* A retained receipt is inspected by number; never create a replacement
   * report when its old queue/file has disappeared or been cancelled. */
  char retained[2049];
  n=snprintf(command,sizeof command,"DSPSPLF SPLF(%s)",receipt);
  code=l400_command_buffer((const unsigned char*)command,(uint32_t)n);if(code)return (int)code;
  if(value(1,retained,sizeof retained)||strlen(retained)!=(size_t)length||memcmp(retained,report,(size_t)length))return fail("CPF0006");
  if(value(3,state,sizeof state))return fail("CPF9898");
  strcpy(number,receipt);
 } else {
  code=l400_command_buffer((const unsigned char*)command,(uint32_t)n);if(code)return (int)code;
  if(l400_result_cstring(0,0,0,(unsigned char*)number,sizeof number,&bytes)||!bytes||number[0]=='0'||strspn(number,"0123456789")!=bytes)return fail("CPF9898");
  if(l400_result_cstring(0,0,8,(unsigned char*)state,sizeof state,&state_bytes)||!state_bytes)return fail("CPF9898");
  if(database_mode) {
   char published_queue[129];
   if(value(7,published_queue,sizeof published_queue)||strcmp(published_queue,queue_id)) {
    fprintf(stderr,"Order-close output queue changed during publication; inspect partial spool effect\n");return fail("CPF0006");
   }
  }
 }
 if(strcmp(state,"Ready")&&strcmp(state,"Held")&&strcmp(state,"Delivered")) {
  fprintf(stderr,"Report %s is %s; explicit operator review required\n",number,state);
  return fail("CPF0006");
 }
 printf("ORDER_REPORT_RECEIPT BATCH(%s) SPLF(%s)\n",id,number);fflush(stdout);
 if(database_mode) {
  code=sql("UPDATE orddemo.ordclose SET receipt='%s' WHERE batch='%s' AND payload='%s' AND queueid='%s' AND (receipt='' OR receipt='%s') RETURNING batch",number,id,escaped,queue_literal,number);
  if(code)return (int)code;
  char saved[17];
  if(value(0,saved,sizeof saved)||strcmp(saved,id))return fail("CPF0006");
 }
 n=snprintf(command,sizeof command,"CHGDTAARA DTAARA(ORDDEMO/LASTRUN) VALUE('%s:%s')",id,number);
 if(n<0||(size_t)n>=sizeof command)return fail("CPF0006");
 code=l400_command_buffer((const unsigned char*)command,(uint32_t)n);
 if(code)fprintf(stderr,"Order-close control failed after report receipt %s; inspect before explicit retry\n",number);
 return (int)code;
}
int order_finish(void) {
 if(transaction_owned)abort_database();
 return (int)l400_finish_program();
}
