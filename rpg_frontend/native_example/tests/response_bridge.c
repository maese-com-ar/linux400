#ifdef L400_RESPONSE_NO_ROWS
#include "dds_response_no_rows.h"
#define l400_rpg_response_fixture l400_rpg_response_no_row_fixture
#else
#include "dds_response.h"
#endif
#define CHECK(x) do {++*checks; if (!(x)) return (uint32_t)__LINE__; } while (0)
static int marked(const uint8_t *p, uint32_t n) {uint32_t i;for(i=0;i<n;++i)if(p[i]!=0x5a)return 0;return 1;}
uint32_t l400_rpg_response_fixture(const uint8_t *wire, uint32_t length, uint32_t selection,
    uint8_t *output, uint32_t capacity, uint32_t *written, uint32_t *checks) {
    uint8_t target[HANDLE_OUT_RECORD_BYTES];
    uint8_t shared[HANDLE_DDS_RESPONSE_MAX_BYTES + HANDLE_OUT_RECORD_BYTES];
    uint8_t bad[HANDLE_DDS_RESPONSE_MAX_BYTES];
    l400_rpg_diagnostic_v1 diag, before_diag;
    uint32_t n=77;
    if (written==NULL || checks==NULL) return 1;
    *checks=0;
    CHECK(wire!=NULL && length<=sizeof bad && output!=NULL && capacity>=sizeof target);
    CHECK(handle_response(wire,length,selection,target,sizeof target,&n,&diag)==0);
    CHECK(n==sizeof target && diag.message_length==0);
    memcpy(output,target,n);*written=n;
    memcpy(shared,wire,length);n=77;
    CHECK(handle_response(shared,length,selection,shared,sizeof shared,&n,NULL)==0);
    CHECK(n==sizeof target && memcmp(shared,target,n)==0);
    memset(target,0x5a,sizeof target);n=77;memset(&diag,0x5a,sizeof diag);before_diag=diag;
    CHECK(handle_response(NULL,length,selection,target,sizeof target,&n,&diag)==L400_RPG_ARGUMENT);
    CHECK(handle_response(wire,length,selection,NULL,sizeof target,&n,&diag)==L400_RPG_ARGUMENT);
    CHECK(handle_response(wire,length,selection,target,sizeof target,NULL,&diag)==L400_RPG_ARGUMENT);
    CHECK(handle_response(wire,length,selection,target,sizeof target-1,&n,&diag)==L400_RPG_CAPACITY);
    CHECK(n==77 && marked(target,sizeof target));
    CHECK(handle_response(wire,27,selection,target,sizeof target,&n,&diag)==L400_RPG_INPUT);
    memcpy(bad,wire,length);bad[10]^=1;
    CHECK(handle_response(bad,length,selection,target,sizeof target,&n,&diag)==L400_RPG_INPUT);
    CHECK(handle_response(wire,length,65534,target,sizeof target,&n,&diag)==L400_RPG_INPUT);
    CHECK(n==77 && marked(target,sizeof target));
    CHECK(memcmp(&diag,&before_diag,sizeof diag)==0);
    return 0;
}
