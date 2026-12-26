#include "l400_format_v1.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(l400_format_field_v1)==36,"descriptor C ABI");
static unsigned checks=0;
#define CHECK(test) do { assert(test); ++checks; } while(0)

static uint8_t *read_source(const char *path,uint32_t *length){
    FILE *file=fopen(path,"rb");assert(file);
    uint8_t *source=malloc(65537);assert(source);
    size_t n=fread(source,1,65537,file);assert(!ferror(file)&&n<=65536);fclose(file);
    *length=(uint32_t)n;return source;
}
static unsigned find(const l400_format_field_v1 *fields,uint32_t count,const char *name){
    for(unsigned i=0;i<count;i++)if(!strcmp((const char*)fields[i].name,name))return i;
    assert(!"missing field");return 0;
}
static void put(uint8_t *record,const l400_format_field_v1 *field,const char *text){
    size_t n=strlen(text);assert(n<=field->width&&n<=65535);
    record[field->offset]=(uint8_t)n;record[field->offset+1]=(uint8_t)(n>>8);
    memset(record+field->offset+2,0,field->width);memcpy(record+field->offset+2,text,n);
}
int main(int argc,char **argv){
    assert(argc==3);uint32_t source_len=0,printer_len=0;
    uint8_t *source=read_source(argv[1],&source_len),*printer=read_source(argv[2],&printer_len);
    l400_format_request_v1 request={source,source_len,L400_FMT_DSPF,(const uint8_t*)"ITEM",4};
    l400_format_field_v1 fields[128],sentinel,before;uint32_t count=0,bytes=0;
    memset(&sentinel,0xa5,sizeof sentinel);memcpy(&before,&sentinel,sizeof before);
    CHECK(l400_format_v1_describe(&request,&sentinel,0,&count,&bytes)==L400_FMT_CAPACITY);
    CHECK(count==5&&bytes<65535);CHECK(!memcmp(&sentinel,&before,sizeof sentinel));
    CHECK(l400_format_v1_describe(&request,fields,128,&count,&bytes)==L400_FMT_OK);
    unsigned qty=find(fields,count,"QTY"),name=find(fields,count,"NAME");
    CHECK(fields[qty].data_type==L400_FMT_DECIMAL&&fields[qty].precision==10&&fields[qty].scale==0&&fields[qty].usage==L400_FMT_BOTH);
    CHECK(fields[name].width==64&&fields[name].usage==L400_FMT_OUTPUT);
    uint8_t *record=malloc(bytes),*saved=malloc(bytes);assert(record&&saved);memset(record,0xa5,bytes);memcpy(saved,record,bytes);
    uint32_t needed=0,bad=0;
    CHECK(l400_format_v1_init(&request,record,bytes-1,&needed)==L400_FMT_CAPACITY);
    CHECK(needed==bytes&&!memcmp(record,saved,bytes));
    CHECK(l400_format_v1_init(&request,record,bytes,&needed)==L400_FMT_OK);
    CHECK(l400_format_v1_validate(&request,record,bytes,&bad)==L400_FMT_RECORD);
    put(record,&fields[find(fields,count,"ID")],"A1");put(record,&fields[name],"Same  ");
    put(record,&fields[find(fields,count,"PRICE")],"999999.99");put(record,&fields[qty],"2147483647");put(record,&fields[find(fields,count,"ACTIVE")],"Y");
    CHECK(l400_format_v1_validate(&request,record,bytes,&bad)==L400_FMT_OK);CHECK(bad==UINT32_MAX);
    CHECK(record[fields[name].offset]==6);memcpy(saved,record,bytes);
    put(record,&fields[qty],"1.0");
    CHECK(l400_format_v1_validate(&request,record,bytes,&bad)==L400_FMT_RECORD);CHECK(bad==qty);
    memcpy(record,saved,bytes);record[6]^=1;
    CHECK(l400_format_v1_validate(&request,record,bytes,&bad)==L400_FMT_RECORD&&bad==UINT32_MAX);
    memcpy(record,saved,bytes);
    l400_format_request_v1 other={printer,printer_len,L400_FMT_PRTF,(const uint8_t*)"DETAIL",6};
    CHECK(l400_format_v1_validate(&other,record,bytes,&bad)==L400_FMT_RECORD);
    CHECK(!memcmp(record,saved,bytes));
    CHECK(l400_format_v1_validate(&request,record,bytes-1,&bad)==L400_FMT_RECORD);
    CHECK(l400_format_v1_describe(NULL,fields,128,&count,&bytes)==L400_FMT_ARGUMENT);
    CHECK(l400_format_v1_init(&request,NULL,0,&needed)==L400_FMT_CAPACITY);
    CHECK(l400_format_v1_validate(&request,NULL,0,&bad)==L400_FMT_ARGUMENT);
    request.kind=99;CHECK(l400_format_v1_describe(&request,fields,128,&count,&bytes)==L400_FMT_ARGUMENT);
    free(record);free(saved);free(source);free(printer);
    printf("PASS native C format bindings: %u checks\n",checks);return 0;
}
