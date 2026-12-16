// SDK layouts are compiled by MSVC instead of duplicating version-dependent unions.
#define _WIN32_WINNT 0x0A00
#include <winsock2.h>
#include <ws2ipdef.h>
#include <windows.h>
#include <d3dkmthk.h>
#include <stdlib.h>
typedef struct { LUID luid; unsigned node; unsigned long long last; } Node;
typedef struct { Node nodes[256]; unsigned count; D3DKMT_ADAPTERINFO adapters[32]; unsigned adapters_count; } Probe;
void lively_gpu_close(Probe *p) { if (!p)return; for(unsigned i=0;i<p->adapters_count;i++){D3DKMT_CLOSEADAPTER c={p->adapters[i].hAdapter};D3DKMTCloseAdapter(&c);}free(p); }
int lively_gpu_open(Probe **output) {
 Probe *p=(Probe*)calloc(1,sizeof(Probe));if(!p)return -1;
 D3DKMT_ENUMADAPTERS2 e={32,p->adapters}; NTSTATUS status=D3DKMTEnumAdapters2(&e);if(status<0){free(p);return status;}p->adapters_count=e.NumAdapters;
 for(unsigned a=0;a<e.NumAdapters;a++){
  D3DKMT_QUERYSTATISTICS s={0};s.Type=D3DKMT_QUERYSTATISTICS_ADAPTER;s.AdapterLuid=p->adapters[a].AdapterLuid;
  status=D3DKMTQueryStatistics(&s);if(status<0){lively_gpu_close(p);return status;}
  unsigned count=s.QueryResult.AdapterInformation.NodeCount;
  for(unsigned n=0;n<count;n++){
   D3DKMT_NODEMETADATA metadata={0};metadata.NodeOrdinalAndAdapterIndex=n;
   D3DKMT_QUERYADAPTERINFO q={p->adapters[a].hAdapter,KMTQAITYPE_NODEMETADATA,&metadata,sizeof(metadata)};
   status=D3DKMTQueryAdapterInfo(&q);if(status<0){lively_gpu_close(p);return status;}
   if(metadata.NodeData.EngineType!=DXGK_ENGINE_TYPE_3D)continue;
   if(p->count==256){lively_gpu_close(p);return -2;}
   Node *node=&p->nodes[p->count++];node->luid=p->adapters[a].AdapterLuid;node->node=n;
  }
 }
 if(!p->count){lively_gpu_close(p);return -3;}*output=p;return 0;
}
int lively_gpu_ticks(Probe *p,unsigned long long *total){
 *total=0;for(unsigned i=0;i<p->count;i++) {D3DKMT_QUERYSTATISTICS s={0};s.Type=D3DKMT_QUERYSTATISTICS_NODE;s.AdapterLuid=p->nodes[i].luid;s.QueryNode.NodeId=p->nodes[i].node;NTSTATUS status=D3DKMTQueryStatistics(&s);if(status<0)return status;*total+=s.QueryResult.NodeInformation.GlobalInformation.RunningTime.QuadPart;}return 0;
}

#include <iphlpapi.h>
#include <netioapi.h>
int lively_net_find(const wchar_t *name,unsigned *index){
 MIB_IF_TABLE2 *table=0;DWORD status=GetIfTable2(&table);if(status)return (int)status;
 int found=0;for(unsigned i=0;i<table->NumEntries;i++) {wchar_t description[IF_MAX_STRING_SIZE+1];wcscpy_s(description,IF_MAX_STRING_SIZE+1,table->Table[i].Description);for(wchar_t *p=description;*p;p++){if(*p=='(')*p='[';else if(*p==')')*p=']';else if(*p=='/'||*p=='\\'||*p=='#')*p='_';}if(wcscmp(description,name)==0){*index=table->Table[i].InterfaceIndex;found=1;break;}}
 FreeMibTable(table);return found?0:ERROR_NOT_FOUND;
}
int lively_net_octets(unsigned index,unsigned long long *down,unsigned long long *up){MIB_IF_ROW2 row={0};row.InterfaceIndex=index;DWORD status=GetIfEntry2(&row);if(status)return (int)status;*down=row.InOctets;*up=row.OutOctets;return 0;}

