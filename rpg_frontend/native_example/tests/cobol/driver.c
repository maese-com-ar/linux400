#include "ordline_records.h"
#include <libcob.h>
#include <stdio.h>
#include <assert.h>
extern int RPGRECORD(uint8_t *, uint8_t *, uint8_t *);
static unsigned checks;
#define CHECK(x) do {++checks;assert(x);}while(0)
static void path(char out[1024],const char *dir,const char *name) {int n=snprintf(out,1024,"%s/%s",dir,name);assert(n>0&&n<1024);}
static void input(const char *dir,const char *name,uint8_t *data,size_t size) {char p[1024];path(p,dir,name);FILE*f=fopen(p,"rb");assert(f);assert(fread(data,1,size,f)==size&&fgetc(f)==EOF);assert(fclose(f)==0);}
static void output(const char *dir,const char *name,uint8_t *data,size_t size) {char p[1024];path(p,dir,name);FILE*f=fopen(p,"wbx");assert(f);assert(fwrite(data,1,size,f)==size);assert(fclose(f)==0);}
int main(int argc,char **argv) {
    assert(argc==2);cob_init(argc,argv);
    ordline_in_record_v1 in;ordline_out_record_v1 out,saved;
    uint32_t written=77,needed;uint8_t text[64];
    for(unsigned n=1;n<=2;++n){char name[32];snprintf(name,sizeof(name),"input%u.bin",n);input(argv[1],name,in.bytes,sizeof(in.bytes));
        memset(&out,0x5a,sizeof(out));CHECK(RPGRECORD(in.bytes,out.bytes,(uint8_t*)&written)==L400_RPG_OK);CHECK(written==sizeof(out.bytes));
        CHECK(ordline_out_get_AMOUNT(&out,text,sizeof(text),&needed)==L400_FMT_OK);
        const char *expected=n==1?"0.20":"9999999899000000.01";CHECK(needed==strlen(expected)&&memcmp(text,expected,needed)==0);
        snprintf(name,sizeof(name),"output%u.bin",n);output(argv[1],name,out.bytes,sizeof(out.bytes));
    }
    saved=out;written=77;in.bytes[0]^=1;CHECK(RPGRECORD(in.bytes,out.bytes,(uint8_t*)&written)==L400_RPG_INPUT);CHECK(written==77&&memcmp(&out,&saved,sizeof(out))==0);in.bytes[0]^=1;
    CHECK(ordline_in_set_QTY(&in,(const uint8_t*)"9999999999",10)==0);CHECK(RPGRECORD(in.bytes,out.bytes,(uint8_t*)&written)==L400_RPG_PROGRAM);CHECK(written==77&&memcmp(&out,&saved,sizeof(out))==0);
    printf("PASS real GnuCOBOL CALL -> generated C adapter -> native RPG: %u C checks; bad record/program error preserve output\n",checks);return 0;
}
