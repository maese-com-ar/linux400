/* Generated static GnuCOBOL procedure shim; no init/lookup/tidy. */
#include "brd.args.h"
#include "brd.service.h"
#include "l400_service_cobol_borrowed_v1.h"
extern int BORROWREAD(unsigned char *state, unsigned char *frame,const l400_service_cobol_borrowed_host_v1 **);
static const uint8_t brd_contract[]={ 76,52,48,48,67,79,66,83,86,67,50,188,0,0,0,76,52,48,48,69,88,80,79,82,84,49,124,123,34,110,97,109,101,34,58,34,82,69,65,68,34,44,34,110,97,116,105,118,101,95,115,121,109,98,111,108,34,58,34,98,111,114,114,111,119,101,100,95,99,111,98,95,114,101,97,100,95,118,49,34,44,34,115,101,109,97,110,116,105,99,95,118,101,114,115,105,111,110,34,58,49,44,34,112,97,114,97,109,101,116,101,114,115,34,58,91,93,44,34,114,101,115,117,108,116,34,58,123,34,107,105,110,100,34,58,34,100,101,99,105,109,97,108,34,44,34,112,114,101,99,105,115,105,111,110,34,58,51,49,44,34,115,99,97,108,101,34,58,50,125,44,34,99,111,110,116,101,120,116,34,58,34,98,111,114,114,111,119,101,100,45,105,109,112,111,114,116,115,45,118,49,34,125 };
uint32_t borrowed_cob_read_v1(void *raw,const l400_service_call_v1 *call,const l400_service_cobol_borrowed_host_v1 *host){
 const l400_service_cobol_borrowed_state_v1 *state=(const l400_service_cobol_borrowed_state_v1*)raw;
 brd_record_v1 args; uint8_t frame[280]; uint32_t rc;
 if(!brd_svc_matches(call)||state==NULL||state->data==NULL||state->length!=103u) return L400_SERVICE_ARGUMENT;
 if(call->result==NULL && 1) return L400_SERVICE_ARGUMENT;
 brd_init(&args);
 memcpy(frame,brd_contract,sizeof(brd_contract)); memcpy(frame+sizeof(brd_contract),args.bytes,sizeof(args.bytes));
 if(host==NULL || host->abi_version!=2 || host->enter==NULL || host->leave==NULL || host->work==NULL) return L400_SERVICE_ARGUMENT;
 rc=host->enter(host->context); if(rc!=0) return rc;
 rc=host->work(host->context,1); if(rc==0) rc=(uint32_t)BORROWREAD(state->data,frame,&host);
 { uint32_t closed=host->leave(host->context); if(rc!=0) return rc; if(closed!=0) return closed; }
 if(memcmp(frame,brd_contract,sizeof(brd_contract))!=0) return L400_SERVICE_CONTRACT;
 memcpy(args.bytes,frame+sizeof(brd_contract),sizeof(args.bytes));
 if(brd_get_RESULT(&args,call->result->data,call->result->capacity,&call->result->length)!=0) return L400_SERVICE_PROVIDER;
 return L400_SERVICE_OK;
}
