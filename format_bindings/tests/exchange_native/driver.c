/* Ordinary standalone test consumer, never a Linux/400 installed program. */
#include <stdio.h>
#include <string.h>
#include <inttypes.h>
#include "exchange.h"
extern uint32_t fixture_dspf_exchange(uint32_t,uint8_t*,uint32_t,uint8_t*,uint32_t,uint32_t*,uint32_t*);
static unsigned checks;
#define CHECK(x) do { ++checks; if (!(x)) {fprintf(stderr,"exchange check %u line %d: %s\n",checks,__LINE__,#x);return 1;} } while(0)
int main(void) {
 ex_m_record_v1 record,initial,returned;
 uint8_t wire[EX_RESPONSE_MAX_BYTES],before[EX_RESPONSE_MAX_BYTES],text[64];
 uint32_t length=0,frames=0,needed=0;ex_info_v1 info;
 CHECK(ex_m_init(&record)==0);
 CHECK(ex_m_set_TITLE(&record,(const uint8_t*)"Program",7)==0);
 CHECK(ex_m_set_AMOUNT(&record,(const uint8_t*)"1.00",4)==0);initial=record;
 CHECK(fixture_dspf_exchange(0,record.bytes,sizeof record.bytes,wire,sizeof wire,&length,&frames)==0);
 CHECK(frames==2);CHECK(ex_info(wire,length,&info)==0 && info.key==17 && info.has_data==1);
 CHECK(ex_get_main(wire,length,&returned)==0);CHECK(memcmp(&returned,&record,sizeof record)==0);
 CHECK(ex_m_get_AMOUNT(&record,text,sizeof text,&needed)==0 && needed==19);
 CHECK(memcmp(text,"9007199254740992.03",19)==0);
 /* Consume the returned decimal exactly, beyond the double integer boundary. */
 uint64_t whole=0;unsigned cents=0;char value[64];
 CHECK(needed<sizeof value);memcpy(value,text,needed);value[needed]=0;
 CHECK(sscanf(value,"%" SCNu64 ".%2u",&whole,&cents)==2);
 uint64_t coefficient=whole*UINT64_C(100)+cents+1;
 int n=snprintf(value,sizeof value,"%" PRIu64 ".%02u",coefficient/100,(unsigned)(coefficient%100));
 CHECK(n==19 && strcmp(value,"9007199254740992.04")==0);
 CHECK(ex_m_set_AMOUNT(&record,(const uint8_t*)value,(uint32_t)n)==0);
 /* A second program-driven exchange starts with current records; CA preserves them. */
 initial=record;length=0;frames=0;
 CHECK(fixture_dspf_exchange(1,record.bytes,sizeof record.bytes,wire,sizeof wire,&length,&frames)==0);
 CHECK(frames==2 && length==28);CHECK(memcmp(&record,&initial,sizeof record)==0);
 CHECK(ex_info(wire,length,&info)==0 && info.kind==2 && info.has_data==0 && info.indicator==12);
 for(uint32_t mode=2;mode<=7;mode++) {
  memset(wire,165,sizeof wire);memcpy(before,wire,sizeof wire);length=77;frames=0;initial=record;
  uint32_t status=fixture_dspf_exchange(mode,record.bytes,sizeof record.bytes,wire,sizeof wire,&length,&frames);
  if(mode==4) {
   CHECK(status==0 && frames==4);CHECK(ex_get_main(wire,length,&returned)==0);
   CHECK(ex_m_get_AMOUNT(&record,text,sizeof text,&needed)==0 && needed==4 && memcmp(text,"3.50",4)==0);
  } else {
   CHECK(status==(mode==2?101u:mode==3?100u:5u));CHECK(length==77);
   CHECK(memcmp(wire,before,sizeof wire)==0);CHECK(memcmp(&record,&initial,sizeof record)==0);
  }
 }
 memset(wire,165,sizeof wire);memcpy(before,wire,sizeof wire);length=77;frames=99;initial=record;
 CHECK(fixture_dspf_exchange(0,record.bytes,sizeof record.bytes,wire,1,&length,&frames)==4);
 CHECK(length==77 && frames==99);CHECK(memcmp(wire,before,sizeof wire)==0 && memcmp(&record,&initial,sizeof record)==0);
 printf("Native C DSPF exchange PASS: %u checks; real Session/driver, CF/CA, cancel/EOF, exact decimal, unchanged output on errors\n",checks);
 return 0;
}
