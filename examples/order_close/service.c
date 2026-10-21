/* Native GnuCOBOL/C bridge for the synthetic order-close workload. */
#include <stdint.h>
#include <stdio.h>
#include <string.h>
extern uint32_t l400_command_buffer(const unsigned char *, uint32_t);
extern uint32_t l400_result_cstring(uint32_t,uint32_t,uint32_t,unsigned char*,uint32_t,uint32_t*);
extern unsigned int l400_last_cpf_code(void), l400_finish_program(void);
extern void l400_set_status_cpf(const char *);
extern _Bool l400_runtime_configured(void);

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
    (strcmp(kind,"OK")&&strcmp(kind,"WAIT")&&strcmp(kind,"BAD")))return fail("CPF0006");
 return 0;
}
int order_validate_line(const char *sku,int32_t length,int32_t quantity) {
 char item[11];
 if(l400_last_cpf_code())return (int)l400_last_cpf_code();
 return token(sku,length,item,sizeof item)&&quantity>0&&quantity<=9999 ? 0 : fail("CPF0006");
}
int order_fail(void) {return fail("CPF0006");}
int order_publish(const char *batch,int32_t batch_length,const char *report,int32_t length) {
 char id[17],escaped[4097],command[4608],number[32],state[32];uint32_t bytes=0,state_bytes=0;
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
 int n=snprintf(command,sizeof command,"L400SPOOL OUTQ(ORDDEMO/ORDOUT) NAME(ORDCLOSE) KEY(order-close-%s) TEXT('%s')",id,escaped);
 if(n<0||(size_t)n>=sizeof command)return fail("CPF0006");
 uint32_t code=l400_command_buffer((const unsigned char*)command,(uint32_t)n);if(code)return (int)code;
 if(l400_result_cstring(0,0,0,(unsigned char*)number,sizeof number,&bytes)||!bytes||number[0]=='0'||strspn(number,"0123456789")!=bytes)return fail("CPF9898");
 if(l400_result_cstring(0,0,8,(unsigned char*)state,sizeof state,&state_bytes)||!state_bytes)return fail("CPF9898");
 if(strcmp(state,"Ready")&&strcmp(state,"Held")&&strcmp(state,"Delivered")) {
  fprintf(stderr,"Report %s is %s; explicit operator review required\n",number,state);
  return fail("CPF0006");
 }
 printf("ORDER_REPORT_RECEIPT BATCH(%s) SPLF(%s)\n",id,number);fflush(stdout);
 n=snprintf(command,sizeof command,"CHGDTAARA DTAARA(ORDDEMO/LASTRUN) VALUE('%s:%s')",id,number);
 if(n<0||(size_t)n>=sizeof command)return fail("CPF0006");
 code=l400_command_buffer((const unsigned char*)command,(uint32_t)n);
 if(code)fprintf(stderr,"Order-close control failed after report receipt %s; inspect before explicit retry\n",number);
 return (int)code;
}
int order_finish(void) {return (int)l400_finish_program();}
