#include "response.h"
#include "verdict.h"
#include "l400_dspf_validation_v1.h"
/* Same signature as GnuCOBOL: every scalar is BY REFERENCE. */
uint32_t validate_c(const uint8_t *candidate,const uint32_t *length,
    const uint32_t *context,uint8_t *output,const uint32_t *capacity,
    uint32_t *written,void *counter) {
    verdict_record_v1 result;
    input_m_record_v1 main_record;
    input_r_record_v1 row_record;
    uint8_t text[64],id[11],field[10],message[128];
    uint32_t needed=0,status;
    int reject;
    if (!candidate || !length || !context || !output || !capacity || !written) return L400_FMT_ARGUMENT;
    if (counter) ++*(uint32_t *)counter;
    if (*context==L400_DSPF_VALIDATION_MAIN) {
        status=input_get_main(candidate,*length,&main_record);
        if (status) return status;
        status=input_m_get_AMOUNT(&main_record,text,sizeof text,&needed);
    } else {
        status=input_get_row(candidate,*length,*context,id,&row_record);
        if (status) return status;
        status=input_r_get_QTY(&row_record,text,sizeof text,&needed);
    }
    if (status) return status;
    reject=needed>0 && text[0]=='-';
    memset(field,' ',sizeof field);memset(message,' ',sizeof message);
    if (reject) memcpy(field,*context==L400_DSPF_VALIDATION_MAIN?"AMOUNT":"QTY",
        *context==L400_DSPF_VALIDATION_MAIN?6u:3u);
    if (verdict_init(&result) || verdict_set_REJECT(&result,(const uint8_t *)(reject?"1":"0"),1)
        || verdict_set_FIELD(&result,field,sizeof field)
        || verdict_set_FIELDLEN(&result,(const uint8_t *)(reject?(*context==L400_DSPF_VALIDATION_MAIN?"6":"3"):"0"),1)
        || verdict_set_MESSAGE2(&result,message,sizeof message)) return L400_FMT_RECORD;
    if (reject) memcpy(message,"nonnegative",11);
    if (verdict_set_MESSAGE1(&result,message,sizeof message)
        || verdict_set_MSGLEN(&result,(const uint8_t *)(reject?"11":"0"),reject?2u:1u)) return L400_FMT_RECORD;
    if (*capacity<sizeof result) return L400_FMT_CAPACITY;
    /* Only caller scratch changes. The host checks the full record before applying. */
    memcpy(output,result.bytes,sizeof result);*written=sizeof result;return 0;
}
