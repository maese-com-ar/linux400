/* Generated static GnuCOBOL procedure shim; no init/lookup/tidy. */
#include "cpst.args.h"
#include "cpst.service.h"
#include "l400_service_cobol_v1.h"
extern int COBE2POST(unsigned char *state, unsigned char *frame);
static const uint8_t cpst_contract[]={ 76,52,48,48,67,79,66,83,86,67,49,192,1,0,0,76,52,48,48,69,88,80,79,82,84,49,124,123,34,110,97,109,101,34,58,34,80,79,83,84,34,44,34,110,97,116,105,118,101,95,115,121,109,98,111,108,34,58,34,99,111,98,95,112,111,115,116,95,118,49,34,44,34,115,101,109,97,110,116,105,99,95,118,101,114,115,105,111,110,34,58,49,44,34,112,97,114,97,109,101,116,101,114,115,34,58,91,123,34,110,97,109,101,34,58,34,68,69,76,84,65,34,44,34,109,111,100,101,34,58,34,118,97,108,117,101,34,44,34,115,99,97,108,97,114,34,58,123,34,107,105,110,100,34,58,34,100,101,99,105,109,97,108,34,44,34,112,114,101,99,105,115,105,111,110,34,58,51,49,44,34,115,99,97,108,101,34,58,50,125,125,44,123,34,110,97,109,101,34,58,34,78,79,84,69,34,44,34,109,111,100,101,34,58,34,99,111,112,121,95,105,110,95,111,117,116,34,44,34,115,99,97,108,97,114,34,58,123,34,107,105,110,100,34,58,34,99,104,97,114,97,99,116,101,114,34,44,34,108,101,110,103,116,104,34,58,56,125,125,44,123,34,110,97,109,101,34,58,34,67,79,85,78,84,34,44,34,109,111,100,101,34,58,34,99,111,112,121,95,111,117,116,34,44,34,115,99,97,108,97,114,34,58,123,34,107,105,110,100,34,58,34,105,110,116,49,54,34,125,125,44,123,34,110,97,109,101,34,58,34,76,79,67,65,76,34,44,34,109,111,100,101,34,58,34,99,111,112,121,95,111,117,116,34,44,34,115,99,97,108,97,114,34,58,123,34,107,105,110,100,34,58,34,105,110,116,49,54,34,125,125,93,44,34,114,101,115,117,108,116,34,58,123,34,107,105,110,100,34,58,34,100,101,99,105,109,97,108,34,44,34,112,114,101,99,105,115,105,111,110,34,58,51,49,44,34,115,99,97,108,101,34,58,50,125,44,34,99,111,110,116,101,120,116,34,58,34,110,111,110,101,34,125 };
uint32_t cob_post_v1(void *raw,const l400_service_call_v1 *call){
 const l400_service_cobol_state_v1 *state=(const l400_service_cobol_state_v1*)raw;
 cpst_record_v1 args; uint8_t frame[667]; uint32_t rc;
 if(!cpst_svc_matches(call)||state==NULL||state->data==NULL||state->length!=103u) return L400_SERVICE_ARGUMENT;
 if(call->result==NULL && 1) return L400_SERVICE_ARGUMENT;
 cpst_init(&args);
 if(cpst_set_P0(&args,call->inputs[0].data,call->inputs[0].length)!=0) return L400_SERVICE_INPUT;
 if(cpst_set_P1(&args,call->inputs[1].data,call->inputs[1].length)!=0) return L400_SERVICE_INPUT;
 memcpy(frame,cpst_contract,sizeof(cpst_contract)); memcpy(frame+sizeof(cpst_contract),args.bytes,sizeof(args.bytes));
 rc=(uint32_t)COBE2POST(state->data,frame); if(rc!=0) return rc;
 if(memcmp(frame,cpst_contract,sizeof(cpst_contract))!=0) return L400_SERVICE_CONTRACT;
 memcpy(args.bytes,frame+sizeof(cpst_contract),sizeof(args.bytes));
 { uint8_t value[34]; uint32_t needed=0; if(cpst_get_P0(&args,value,sizeof(value),&needed)!=0 || needed!=call->inputs[0].length || memcmp(value,call->inputs[0].data,needed)!=0) return L400_SERVICE_PROVIDER; }
 if(cpst_get_P1(&args,call->outputs[0].data,call->outputs[0].capacity,&call->outputs[0].length)!=0) return L400_SERVICE_PROVIDER;
 if(cpst_get_P2(&args,call->outputs[1].data,call->outputs[1].capacity,&call->outputs[1].length)!=0) return L400_SERVICE_PROVIDER;
 if(cpst_get_P3(&args,call->outputs[2].data,call->outputs[2].capacity,&call->outputs[2].length)!=0) return L400_SERVICE_PROVIDER;
 if(cpst_get_RESULT(&args,call->result->data,call->result->capacity,&call->result->length)!=0) return L400_SERVICE_PROVIDER;
 return L400_SERVICE_OK;
}
