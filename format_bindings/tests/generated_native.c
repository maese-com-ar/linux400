#include "ordapp_item.h"
#include "ordapp_item.h" /* A generated declaration may be included twice. */
#include "ordapp_detail.h"
#include "ordapp_empty.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>

static unsigned checks;
#define CHECK(test) do { assert(test); ++checks; } while (0)
#define TEXT(text) (const uint8_t *)(text), (uint32_t)(sizeof(text)-1)
_Static_assert(sizeof(ordapp_item_record_v1)==ORDAPP_ITEM_RECORD_BYTES,"record bytes, no C padding");
_Static_assert(sizeof(ordapp_detail_record_v1)==ORDAPP_DETAIL_RECORD_BYTES,"printer bytes");

static uint8_t *read_source(const char *path,uint32_t *length) {
    FILE *file=fopen(path,"rb"); assert(file);
    uint8_t *source=malloc(65537); assert(source);
    size_t n=fread(source,1,65537,file); assert(!ferror(file)&&n<=65536);
    assert(fclose(file)==0); source[n]=0; *length=(uint32_t)n; return source;
}
#define METADATA(prefix,field_name,index) do { \
    const l400_format_field_v1 *f=&fields[index]; \
    CHECK(!strcmp((const char *)f->name,#field_name) && f->offset==prefix##_FIELD_##field_name##_OFFSET \
      && f->width==prefix##_FIELD_##field_name##_WIDTH && f->data_type==prefix##_FIELD_##field_name##_TYPE \
      && f->precision==prefix##_FIELD_##field_name##_PRECISION && f->scale==prefix##_FIELD_##field_name##_SCALE \
      && f->usage==prefix##_FIELD_##field_name##_USAGE); \
} while (0)

int main(int argc,char **argv) {
    assert(argc==3);
    uint32_t display_len,printer_len,bytes=0,count=0,needed=0,bad=0;
    uint8_t *display=read_source(argv[1],&display_len),*printer=read_source(argv[2],&printer_len);
    l400_format_request_v1 req={display,display_len,L400_FMT_DSPF,(const uint8_t *)"ITEM",4};
    l400_format_field_v1 fields[128];
    CHECK(l400_format_v1_describe(&req,fields,128,&count,&bytes)==L400_FMT_OK);
    CHECK(count==ORDAPP_ITEM_FIELD_COUNT && bytes==ORDAPP_ITEM_RECORD_BYTES);
    METADATA(ORDAPP_ITEM,ID,0); METADATA(ORDAPP_ITEM,NAME,1); METADATA(ORDAPP_ITEM,PRICE,2);
    METADATA(ORDAPP_ITEM,QTY,3); METADATA(ORDAPP_ITEM,ACTIVE,4);

    struct { uint8_t before[8]; ordapp_item_record_v1 record; uint8_t after[8]; } guarded;
    memset(&guarded,0xa5,sizeof guarded);
    ordapp_item_record_v1 *record=&guarded.record,saved;
    uint8_t rust_init[ORDAPP_ITEM_RECORD_BYTES];
    CHECK(ordapp_item_init(NULL)==L400_FMT_ARGUMENT);
    CHECK(ordapp_item_init(record)==L400_FMT_OK);
    CHECK(l400_format_v1_init(&req,rust_init,sizeof rust_init,&needed)==L400_FMT_OK);
    CHECK(needed==sizeof rust_init && !memcmp(record->bytes,rust_init,sizeof rust_init));
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_RECORD && bad==2);
    CHECK(ordapp_item_set_ID(record,TEXT("A1"))==L400_FMT_OK);
    CHECK(ordapp_item_set_NAME(record,TEXT("Same  "))==L400_FMT_OK);
    CHECK(ordapp_item_set_PRICE(record,TEXT("999999.99"))==L400_FMT_OK);
    CHECK(ordapp_item_set_QTY(record,TEXT("2147483647"))==L400_FMT_OK);
    CHECK(ordapp_item_set_ACTIVE(record,TEXT("Y"))==L400_FMT_OK);
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_OK && bad==UINT32_MAX);
    saved=*record;

    uint8_t output[80],original[80]; memset(output,0xa5,sizeof output); memcpy(original,output,sizeof output);
    CHECK(ordapp_item_get_NAME(record,output,5,&needed)==L400_FMT_CAPACITY && needed==6);
    CHECK(!memcmp(output,original,sizeof output));
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_OK && needed==6);
    CHECK(!memcmp(output,"Same  ",6) && output[6]==0xa5);
    CHECK(ordapp_item_get_NAME(record,NULL,0,&needed)==L400_FMT_CAPACITY && needed==6);
    CHECK(ordapp_item_get_NAME(record,NULL,6,&needed)==L400_FMT_ARGUMENT);
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,NULL)==L400_FMT_ARGUMENT);

    uint8_t too_long[65]; memset(too_long,'a',sizeof too_long);
    CHECK(ordapp_item_set_NAME(record,too_long,sizeof too_long)==L400_FMT_CAPACITY);
    CHECK(!memcmp(record,&saved,sizeof saved));
    CHECK(ordapp_item_set_NAME(record,TEXT("a\n"))==L400_FMT_RECORD);
    CHECK(ordapp_item_set_NAME(record,NULL,1)==L400_FMT_ARGUMENT);
    CHECK(!memcmp(record,&saved,sizeof saved));
    CHECK(ordapp_item_set_NAME(record,record->bytes+ORDAPP_ITEM_FIELD_NAME_OFFSET+3,5)==L400_FMT_OK);
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_OK && needed==5 && !memcmp(output,"ame  ",5));
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_OK);
    CHECK(ordapp_item_set_NAME(record,NULL,0)==L400_FMT_OK);
    CHECK(ordapp_item_get_NAME(record,NULL,0,&needed)==L400_FMT_OK && needed==0);
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_OK);

    *record=saved; record->bytes[ORDAPP_ITEM_FIELD_NAME_OFFSET+2+63]='X';
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_RECORD);
    *record=saved; record->bytes[ORDAPP_ITEM_FIELD_NAME_OFFSET]=65;
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_RECORD);
    *record=saved; record->bytes[ORDAPP_ITEM_FIELD_NAME_OFFSET+2]=0xff;
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_RECORD);
    *record=saved; record->bytes[6]^=1;
    ordapp_item_record_v1 malformed=*record;
    CHECK(ordapp_item_set_NAME(record,TEXT("Other"))==L400_FMT_RECORD);
    CHECK(!memcmp(record,&malformed,sizeof malformed));
    CHECK(ordapp_item_get_NAME(record,output,sizeof output,&needed)==L400_FMT_RECORD);
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_RECORD && bad==UINT32_MAX);
    *record=saved;
    CHECK(ordapp_item_set_QTY(record,TEXT("1.0"))==L400_FMT_OK); /* Editable draft, not a typed integer. */
    CHECK(ordapp_item_get_QTY(record,output,sizeof output,&needed)==L400_FMT_OK && needed==3);
    CHECK(ordapp_item_validate(record,&req,&bad)==L400_FMT_RECORD && bad==3);
    *record=saved;
    CHECK(ordapp_item_write_slot(record,UINT32_MAX,1,TEXT("x"))==L400_FMT_ARGUMENT);
    CHECK(ordapp_item_read_slot(record,ORDAPP_ITEM_RECORD_BYTES,1,output,sizeof output,&needed)==L400_FMT_ARGUMENT);
    CHECK(!memcmp(record,&saved,sizeof saved));
    for(unsigned i=0;i<8;i++) CHECK(guarded.before[i]==0xa5 && guarded.after[i]==0xa5);

    /* A regenerated display usage is a different program record. */
    uint8_t *changed=malloc(display_len+1); assert(changed); memcpy(changed,display,display_len+1);
    char *qty=strstr((char *)changed,"     A            QTY"); assert(qty && qty[37]=='B'); qty[37]='I';
    l400_format_request_v1 different=req; different.source=changed;
    CHECK(ordapp_item_validate(record,&different,&bad)==L400_FMT_RECORD && bad==UINT32_MAX);
    CHECK(!memcmp(record,&saved,sizeof saved));

    l400_format_request_v1 detail={printer,printer_len,L400_FMT_PRTF,(const uint8_t *)"DETAIL",6};
    CHECK(l400_format_v1_describe(&detail,fields,128,&count,&bytes)==L400_FMT_OK);
    CHECK(count==ORDAPP_DETAIL_FIELD_COUNT && bytes==ORDAPP_DETAIL_RECORD_BYTES);
    METADATA(ORDAPP_DETAIL,ID,0); METADATA(ORDAPP_DETAIL,NAME,1); METADATA(ORDAPP_DETAIL,PRICE,2);
    METADATA(ORDAPP_DETAIL,QTY,3); METADATA(ORDAPP_DETAIL,AMOUNT,4);
    ordapp_detail_record_v1 report;
    CHECK(ordapp_detail_init(&report)==L400_FMT_OK);
    CHECK(ordapp_detail_set_ID(&report,TEXT("A1"))==L400_FMT_OK);
    CHECK(ordapp_detail_set_NAME(&report,TEXT("Same  "))==L400_FMT_OK);
    CHECK(ordapp_detail_set_PRICE(&report,TEXT("0.10"))==L400_FMT_OK);
    CHECK(ordapp_detail_set_QTY(&report,TEXT("2"))==L400_FMT_OK);
    CHECK(ordapp_detail_set_AMOUNT(&report,TEXT("9999999999999999.99"))==L400_FMT_OK);
    CHECK(ordapp_detail_validate(&report,&detail,&bad)==L400_FMT_OK);
    CHECK(ordapp_detail_get_AMOUNT(&report,output,sizeof output,&needed)==L400_FMT_OK && needed==19 && !memcmp(output,"9999999999999999.99",19));
    CHECK(ordapp_detail_validate(&report,&req,&bad)==L400_FMT_RECORD);

    const uint8_t empty_source[]="     A          R EMPTY\n     A                                  1  1'Hello'";
    l400_format_request_v1 empty={empty_source,sizeof empty_source-1,L400_FMT_PRTF,(const uint8_t *)"EMPTY",5};
    ordapp_empty_record_v1 empty_record;
    CHECK(ORDAPP_EMPTY_FIELD_COUNT==0 && ORDAPP_EMPTY_HEADER_BYTES==ORDAPP_EMPTY_RECORD_BYTES);
    CHECK(ordapp_empty_init(&empty_record)==L400_FMT_OK);
    CHECK(ordapp_empty_validate(&empty_record,&empty,&bad)==L400_FMT_OK);
    free(changed); free(display); free(printer);
    printf("PASS generated C declarations: %u checks\n",checks); return 0;
}
