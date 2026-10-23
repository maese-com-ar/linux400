#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <libcob.h>
#include "response.h"
_Static_assert(DEMO_RESPONSE_M_RECORD_BYTES <= 512, "fixture main output capacity");
extern uint32_t fixture_dspf_response(uint32_t, uint8_t *, uint32_t, uint32_t *);
extern int consume__response(uint8_t *, uint32_t *, uint8_t *, uint32_t *, uint32_t *, uint32_t *);
static unsigned checks;
#define CHECK(x) do { ++checks; if (!(x)) { fprintf(stderr,"check %u failed at line %d: %s\n", checks, __LINE__, #x); return 1; } } while (0)
int main(int argc, char **argv) {
    uint8_t wire[DEMO_RESPONSE_RESPONSE_MAX_BYTES], bad[DEMO_RESPONSE_RESPONSE_MAX_BYTES];
    uint8_t output[512], before[512], text[64], id[11];
    uint32_t length=0, needed=0, action=0, total=0, status=0;
    demo_response_info_v1 info, old_info;
    demo_response_m_record_v1 main_record, old_main;
    demo_response_r_record_v1 row_record;
    l400_format_request_v1 request={demo_response_source,(uint32_t)sizeof demo_response_source,
        L400_FMT_DSPF,demo_response_format,(uint32_t)sizeof demo_response_format};
    cob_init(argc,argv);
    CHECK(fixture_dspf_response(0,wire,sizeof wire,&length)==0);
    CHECK(demo_response_info(wire,length,&info)==0);
    CHECK(info.key==17 && info.kind==1 && info.indicator==91 && info.has_data==1);
    CHECK(info.rows==2 && info.selected==1);
    CHECK(demo_response_get_main(wire,length,&main_record)==0);
    CHECK(demo_response_m_get_AMOUNT(&main_record,text,sizeof text,&needed)==0);
    CHECK(needed==19 && memcmp(text,"9007199254740992.03",19)==0);
    CHECK(demo_response_get_row(wire,length,info.selected,id,&row_record)==0);
    CHECK(strcmp((const char *)id,"A2")==0);
    CHECK(demo_response_r_get_QTY(&row_record,text,sizeof text,&needed)==0);
    CHECK(needed==1 && text[0]=='5');
    memset(output,165,sizeof output);
    CHECK(consume__response(wire,&length,output,&action,&total,&status)==0);
    CHECK(status==0 && action==17 && total==15);
    memcpy(main_record.bytes,output,sizeof main_record.bytes);
    CHECK(demo_response_m_validate(&main_record,&request,NULL)==0);
    CHECK(demo_response_m_get_AMOUNT(&main_record,text,sizeof text,&needed)==0);
    CHECK(needed==19 && memcmp(text,"9007199254740992.04",19)==0);
    CHECK(fixture_dspf_response(3,wire,sizeof wire,&length)==0);
    CHECK(demo_response_info(wire,length,&info)==0 && info.key==18 && info.indicator==0);
    CHECK(fixture_dspf_response(2,wire,sizeof wire,&length)==0);
    CHECK(demo_response_info(wire,length,&info)==0 && info.rows==0 && info.selected==65535);
    CHECK(consume__response(wire,&length,output,&action,&total,&status)==0);
    CHECK(status==0 && action==17 && total==0);
    CHECK(fixture_dspf_response(1,wire,sizeof wire,&length)==0 && length==28);
    CHECK(demo_response_info(wire,length,&info)==0 && info.kind==2 && info.has_data==0 && info.indicator==12);
    memset(&main_record,165,sizeof main_record); old_main=main_record;
    CHECK(demo_response_get_main(wire,length,&main_record)==L400_FMT_RECORD);
    CHECK(memcmp(&main_record,&old_main,sizeof main_record)==0);
    memset(output,165,sizeof output);memcpy(before,output,sizeof output);
    CHECK(consume__response(wire,&length,output,&action,&total,&status)==0);
    CHECK(status==0 && action==12 && total==0 && memcmp(output,before,sizeof output)==0);
    CHECK(fixture_dspf_response(0,wire,sizeof wire,&length)==0);
    memcpy(bad,wire,length);bad[10]=92;
    memset(&info,165,sizeof info);old_info=info;
    CHECK(demo_response_info(bad,length,&info)==L400_FMT_RECORD);
    CHECK(memcmp(&info,&old_info,sizeof info)==0);
    CHECK(demo_response_get_main(bad,length,&main_record)==L400_FMT_RECORD);
    CHECK(memcmp(&main_record,&old_main,sizeof main_record)==0);
    memset(output,165,sizeof output);memcpy(before,output,sizeof output);
    CHECK(consume__response(bad,&length,output,&action,&total,&status)==0);
    CHECK(status==L400_FMT_RECORD && memcmp(output,before,sizeof output)==0);
    CHECK(demo_response_get_row(wire,length,2,id,&row_record)==L400_FMT_RECORD);
    CHECK(demo_response_info(wire,27,&info)==L400_FMT_RECORD);
    memset(output,165,sizeof output);memcpy(before,output,sizeof output);
    CHECK(fixture_dspf_response(0,output,1,&needed)==L400_FMT_CAPACITY);
    CHECK(needed==length && memcmp(output,before,sizeof output)==0);
    CHECK(fixture_dspf_response(4,output,sizeof output,&needed)==L400_FMT_RECORD);
    CHECK(memcmp(output,before,sizeof output)==0);
    printf("C/COBOL real Session response PASS: %u checks; CF17/18, CA12, rows/selection, QTY15, AMOUNT9007199254740992.04\n",checks);
    cob_tidy();return 0;
}
