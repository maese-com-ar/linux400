/* Generated static GnuCOBOL procedure shim; no init/lookup/tidy. */
#include "crd.args.h"
#include "crd.service.h"
#include "l400_service_cobol_v1.h"
extern int COBE2READ(unsigned char *state, unsigned char *frame);
static const uint8_t crd_contract[]={ 76,52,48,48,67,79,66,83,86,67,49,164,0,0,0,76,52,48,48,69,88,80,79,82,84,49,124,123,34,110,97,109,101,34,58,34,82,69,65,68,34,44,34,110,97,116,105,118,101,95,115,121,109,98,111,108,34,58,34,99,111,98,95,114,101,97,100,95,118,49,34,44,34,115,101,109,97,110,116,105,99,95,118,101,114,115,105,111,110,34,58,49,44,34,112,97,114,97,109,101,116,101,114,115,34,58,91,93,44,34,114,101,115,117,108,116,34,58,123,34,107,105,110,100,34,58,34,100,101,99,105,109,97,108,34,44,34,112,114,101,99,105,115,105,111,110,34,58,51,49,44,34,115,99,97,108,101,34,58,50,125,44,34,99,111,110,116,101,120,116,34,58,34,110,111,110,101,34,125 };
uint32_t cob_read_v1(void *raw,const l400_service_call_v1 *call){
 const l400_service_cobol_state_v1 *state=(const l400_service_cobol_state_v1*)raw;
 crd_record_v1 args; uint8_t frame[256]; uint32_t rc;
 if(!crd_svc_matches(call)||state==NULL||state->data==NULL||state->length!=103u) return L400_SERVICE_ARGUMENT;
 if(call->result==NULL && 1) return L400_SERVICE_ARGUMENT;
 crd_init(&args);
 memcpy(frame,crd_contract,sizeof(crd_contract)); memcpy(frame+sizeof(crd_contract),args.bytes,sizeof(args.bytes));
 rc=(uint32_t)COBE2READ(state->data,frame); if(rc!=0) return rc;
 if(memcmp(frame,crd_contract,sizeof(crd_contract))!=0) return L400_SERVICE_CONTRACT;
 memcpy(args.bytes,frame+sizeof(crd_contract),sizeof(args.bytes));
 if(crd_get_RESULT(&args,call->result->data,call->result->capacity,&call->result->length)!=0) return L400_SERVICE_PROVIDER;
 return L400_SERVICE_OK;
}
