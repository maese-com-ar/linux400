/* Real linked C consumer of generated RPG native procedures, fixture only. */
#include "rpg_post.h"
uint32_t l400_rpg_service_consumer(const l400_service_host_v1 *host, uint32_t policy,
    uint32_t expected_status, const uint8_t *expected, uint32_t length, uint32_t small) {
    /* RPG fields are fixed-width bytes, without C string terminators. */
    uint8_t note[8],receipt[6],flag[4],result[34];
    memcpy(note, "before  ", sizeof(note));
    memcpy(flag, "*OFF", sizeof(flag));
    const uint8_t *p=(const uint8_t*)(policy==0?"0":"1");
    l400_service_input_v1 in[5]={{0,(const uint8_t*)"0.01",4},{1,note,8},
        {2,(const uint8_t*)"0",1},{3,flag,4},{4,p,1}};
    l400_service_output_v1 out[3]={{1,note,8,77},{2,receipt,6,88},{3,flag,4,99}},
        ret={UINT32_MAX,result,small?1u:34u,111};
    uint32_t rc;
    memset(receipt,'#',sizeof(receipt));memset(result,'?',sizeof(result));
    rc=rpg_post_invoke(host,in,out,&ret);
    if (rc!=expected_status) return 101;
    if (rc!=0) {
        if (memcmp(note,"before  ",8)!=0 || memcmp(flag,"*OFF",4)!=0 ||
            memcmp(receipt,"######",6)!=0 || out[0].length!=77 || out[1].length!=88 ||
            out[2].length!=99 || ret.length!=111) return 102;
        for (size_t i=0;i<sizeof(result);i++) if (result[i]!='?') return 103;
        return rc;
    }
    if (expected==NULL || length>=sizeof(result) || ret.length!=length ||
        memcmp(result,expected,length)!=0 || result[length]!='?' ||
        memcmp(note,"POSTED  ",8)!=0 || out[0].length!=8 || out[1].length!=1 ||
        receipt[0]!='8' || receipt[1]!='#' || out[2].length!=3 || memcmp(flag,"*ONF",4)!=0)
        return 104;
    return 0;
}
