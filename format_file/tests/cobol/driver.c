#include "ord_item.h"
#include "ord_detail.h"
#include "ord_empty.h"
#include <libcob.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

extern int FORMATDEMO(unsigned char*,unsigned char*,unsigned char*);
extern int NAMESDEMO(void);
static unsigned checks;
#define CHECK(test) do {assert(test);++checks;} while(0)
static void path(char output[1024],const char *dir,const char *name){
    int n=snprintf(output,1024,"%s/%s",dir,name);assert(n>0&&n<1024);
}
static void read_record(const char *dir,const char *name,uint8_t *output,size_t bytes){
    char p[1024];path(p,dir,name);FILE *f=fopen(p,"rb");assert(f);
    assert(fread(output,1,bytes,f)==bytes&&fgetc(f)==EOF);assert(fclose(f)==0);
}
static void write_record(const char *dir,const char *name,const uint8_t *data,size_t bytes){
    char p[1024];path(p,dir,name);FILE *f=fopen(p,"wbx");assert(f);
    assert(fwrite(data,1,bytes,f)==bytes);assert(fclose(f)==0);
}
static uint8_t *read_source(const char *p,uint32_t *bytes){
    FILE *f=fopen(p,"rb");assert(f);uint8_t *data=malloc(65537);assert(data);
    size_t n=fread(data,1,65537,f);assert(n<=65536&&!ferror(f));assert(fclose(f)==0);*bytes=(uint32_t)n;return data;
}
int main(int argc,char **argv){
    assert(argc==4);cob_init(argc,argv);CHECK(NAMESDEMO()==0);
    uint32_t dlen,plen,bad,needed;uint8_t *d=read_source(argv[2],&dlen),*p=read_source(argv[3],&plen);
    l400_format_request_v1 display={d,dlen,L400_FMT_DSPF,(const uint8_t *)"ITEM",4};
    l400_format_request_v1 printer={p,plen,L400_FMT_PRTF,(const uint8_t *)"DETAIL",6};
    struct {uint8_t before[8];ord_item_record_v1 record;uint8_t after[8];} item;
    struct {uint8_t before[8];ord_detail_record_v1 record;uint8_t after[8];} detail;
    ord_empty_record_v1 empty,expected_empty;
    for(unsigned n=1;n<=2;n++){
        memset(&item,0xa5,sizeof item);memset(&detail,0xa5,sizeof detail);memset(&empty,0xa5,sizeof empty);
        char name[32];snprintf(name,sizeof name,"input%u.bin",n);read_record(argv[1],name,item.record.bytes,sizeof item.record);
        CHECK(ord_item_validate(&item.record,&display,&bad)==L400_FMT_OK);
        CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==0);
        CHECK(ord_item_validate(&item.record,&display,&bad)==L400_FMT_OK);
        CHECK(ord_detail_validate(&detail.record,&printer,&bad)==L400_FMT_OK);
        CHECK(ord_empty_init(&expected_empty)==L400_FMT_OK);
        CHECK(!memcmp(&empty,&expected_empty,sizeof empty));
        uint8_t name_text[64];CHECK(ord_detail_get_NAME(&detail.record,name_text,sizeof name_text,&needed)==L400_FMT_OK&&needed==6&&!memcmp(name_text,"Same  ",6));
        for(unsigned i=0;i<8;i++)CHECK(item.before[i]==0xa5&&item.after[i]==0xa5&&detail.before[i]==0xa5&&detail.after[i]==0xa5);
        snprintf(name,sizeof name,"display%u.bin",n);write_record(argv[1],name,item.record.bytes,sizeof item.record);
        snprintf(name,sizeof name,"detail%u.bin",n);write_record(argv[1],name,detail.record.bytes,sizeof detail.record);
    }
    write_record(argv[1],"empty.bin",empty.bytes,sizeof empty);
    /* Empty character values exercise both zero-length get and set in COBOL. */
    read_record(argv[1],"input1.bin",item.record.bytes,sizeof item.record);
    CHECK(ord_item_set_NAME(&item.record,NULL,0)==L400_FMT_OK);
    CHECK(ord_item_set_ACTIVE(&item.record,NULL,0)==L400_FMT_OK);
    CHECK(ord_item_validate(&item.record,&display,&bad)==L400_FMT_OK);
    CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==0);
    CHECK(ord_item_validate(&item.record,&display,&bad)==L400_FMT_OK);
    CHECK(ord_detail_validate(&detail.record,&printer,&bad)==L400_FMT_OK);
    CHECK(ord_detail_get_NAME(&detail.record,NULL,0,&needed)==L400_FMT_OK&&needed==0);
    ord_item_record_v1 saved=item.record;ord_detail_record_v1 saved_output=detail.record;
    item.record.bytes[6]^=1;
    CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==L400_FMT_RECORD);
    CHECK(!memcmp(&detail.record,&saved_output,sizeof saved_output));
    item.record=saved;item.record.bytes[ORD_ITEM_FIELD_ID_OFFSET+1]=1;
    CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==L400_FMT_RECORD);
    CHECK(!memcmp(&detail.record,&saved_output,sizeof saved_output));
    item.record=saved;item.record.bytes[ORD_ITEM_FIELD_ID_OFFSET]=11;
    CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==L400_FMT_RECORD);
    CHECK(!memcmp(&detail.record,&saved_output,sizeof saved_output));
    item.record=saved;item.record.bytes[ORD_ITEM_FIELD_NAME_OFFSET+2+63]='X';
    CHECK(FORMATDEMO(item.record.bytes,detail.record.bytes,empty.bytes)==L400_FMT_RECORD);
    CHECK(!memcmp(&detail.record,&saved_output,sizeof saved_output));
    free(d);free(p);printf("PASS native COBOL generated bindings: %u C checks; COBOL size/type/setter guards also passed\n",checks);return 0;
}
