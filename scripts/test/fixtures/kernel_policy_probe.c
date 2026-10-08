/* Real syscalls in the disposable VM; ordinary clients have no capabilities. */
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <grp.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/file.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <arpa/inet.h>
#include <poll.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <unistd.h>
static const char *path="/l400/probe";
static unsigned checks;
static void fail(const char *what) {perror(what);exit(1);}
static void attr(const char *key,const char *value) {
    if(setxattr(path,key,value,strlen(value),0))fail(key);
}
static void auth(const char *value) {attr("user.l400.auth",value);}
static void check(const char *name,uid_t uid,gid_t group,int operation,int expected) {
    pid_t pid=fork();if(pid<0)fail("fork");
    if(pid==0) {
        if(group==UINT32_MAX) {
            gid_t *groups=calloc(65536,sizeof(gid_t));if(!groups)_exit(90);
            for(unsigned i=0;i<65536;i++)groups[i]=i;
            if(setgroups(65536,groups))_exit(90);
            free(groups);
        } else if(setgroups(1,&group))_exit(90);
        if(setgid(1001)||seteuid(uid))_exit(90);
        errno=0;
        if(operation==3) {
            char *args[]={"true",NULL};execv(path,args);
            _exit(errno==EACCES?10:91);
        }
        int fd=open(path,operation==1?O_WRONLY:operation==2?O_RDWR|O_TRUNC:O_RDONLY);
        if(fd>=0){close(fd);_exit(0);}
        _exit(errno==EACCES?10:91);
    }
    int status;if(waitpid(pid,&status,0)!=pid)fail("waitpid");
    int code=WIFEXITED(status)?WEXITSTATUS(status):-1;
    if(code!=(expected?0:10)) {fprintf(stderr,"FAIL %s: status %d\n",name,code);exit(1);}
    printf("PASS %s\n",name);fflush(stdout);checks++;
}
static void metadata(const char *name,uid_t uid,const char *key,int operation,int expected) {
    pid_t pid=fork();if(pid<0)fail("fork");
    if(pid==0) {
        if(seteuid(uid))_exit(90);
        int rc;
        if(operation==1)rc=removexattr("/l400/metadata",key);
        else if(operation==2) {
            int fd=open("/l400/metadata",O_RDONLY);if(fd<0)_exit(91);
            rc=fsetxattr(fd,key,"test",4,0);close(fd);
        } else rc=setxattr("/l400/metadata",key,"test",4,0);
        _exit(rc==0?0:errno==EACCES?10:91);
    }
    int status;if(waitpid(pid,&status,0)!=pid)fail("waitpid");
    int code=WIFEXITED(status)?WEXITSTATUS(status):-1;
    if(code!=(expected?0:10)){fprintf(stderr,"FAIL %s: status %d\n",name,code);exit(1);}
    printf("PASS %s\n",name);fflush(stdout);checks++;
}
static void ns_fixture(const char *name,int tagged,int directory,mode_t mode) {
    if(directory) { if(mkdir(name,mode))fail("namespace mkdir"); }
    else { int fd=open(name,O_CREAT|O_EXCL|O_WRONLY,mode);if(fd<0)fail("namespace create");close(fd); }
    if(chmod(name,mode)||chown(name,1001,1001))fail("namespace permissions");
    if(tagged) {
        if(setxattr(name,"user.l400.objtype",directory?"*LIB":"*PGM",4,0)||
           setxattr(name,"user.l400.owner_uid","1001",4,0)||
           setxattr(name,"user.l400.auth","*PUBLIC:*ALL",strlen("*PUBLIC:*ALL"),0))fail("namespace tag");
    }
}
static void namespace_check(const char *name,uid_t uid,const char *from,const char *to,int operation,int expected) {
    pid_t pid=fork();if(pid<0)fail("namespace fork");
    if(pid==0) {
        gid_t group=1001;
        if(setgroups(1,&group)||setgid(1001)||seteuid(uid))_exit(90);
        int rc;
        if(operation==0)rc=unlink(from);
        else if(operation==1)rc=rename(from,to);
        else if(operation==2)rc=link(from,to);
        else if(operation==3)rc=rmdir(from);
        else if(operation==4)rc=renameat2(AT_FDCWD,from,AT_FDCWD,to,RENAME_EXCHANGE);
        else if(operation==5){int fd=open(from,O_CREAT|O_EXCL|O_WRONLY,0600);rc=fd<0?-1:0;if(fd>=0)close(fd);}
        else if(operation==6)rc=mkdir(from,0700);
        else if(operation==7)rc=symlink(to,from);
        else if(operation==8)rc=mkfifo(from,0600);
        else if(operation==9){
            int dir=open(from,O_RDONLY|O_DIRECTORY);if(dir<0)_exit(91);
            int fd=openat(dir,to,O_CREAT|O_EXCL|O_WRONLY,0600);rc=fd<0?-1:0;
            int saved=errno;if(fd>=0)close(fd);close(dir);errno=saved;
        } else if(operation==10)rc=removexattr(from,"user.l400.objtype");
        else _exit(92);
        _exit(rc==0?0:errno==EACCES?10:91);
    }
    int status;if(waitpid(pid,&status,0)!=pid)fail("namespace wait");
    int code=WIFEXITED(status)?WEXITSTATUS(status):-1;
    if(code!=(expected?0:10)){fprintf(stderr,"FAIL %s: status %d\n",name,code);exit(1);}
    printf("PASS %s\n",name);fflush(stdout);checks++;
}
static void namespace_tests(void) {
    if(mkdir("/l400/ns",0777)||chmod("/l400/ns",0777))fail("namespace root");
    ns_fixture("/l400/ns/tagged",1,0,0666);
    ns_fixture("/l400/ns/native",0,0,0666);
    ns_fixture("/l400/ns/library",1,1,0777);
    namespace_check("owner cannot unlink tagged object",1001,"/l400/ns/tagged",NULL,0,0);
    namespace_check("owner cannot rename tagged object",1001,"/l400/ns/tagged","/l400/ns/renamed",1,0);
    namespace_check("owner cannot hardlink tagged object",1001,"/l400/ns/tagged","/l400/ns/alias",2,0);
    namespace_check("native source cannot replace tagged object",1001,"/l400/ns/native","/l400/ns/tagged",1,0);
    namespace_check("exchange cannot replace tagged target",1001,"/l400/ns/native","/l400/ns/tagged",4,0);
    namespace_check("exchange cannot move tagged source",1001,"/l400/ns/tagged","/l400/ns/native",4,0);
    namespace_check("owner cannot remove tagged library",1001,"/l400/ns/library",NULL,3,0);
    namespace_check("native hardlink remains available",1001,"/l400/ns/native","/l400/ns/alias",2,1);
    namespace_check("native unlink remains available",1001,"/l400/ns/alias",NULL,0,1);
    namespace_check("negative rename destination is safe",1001,"/l400/ns/native","/l400/ns/moved",1,1);
    ns_fixture("/l400/ns/replacement",0,0,0666);
    namespace_check("native replacement remains available",1001,"/l400/ns/moved","/l400/ns/replacement",1,1);
    ns_fixture("/l400/ns/directory",0,1,0777);
    namespace_check("native directory removal remains available",1001,"/l400/ns/directory",NULL,3,1);
    if(symlink("/l400/ns/tagged","/l400/ns/symlink"))fail("namespace symlink");
    namespace_check("unlink symlink does not touch tagged target",1001,"/l400/ns/symlink",NULL,0,1);
    ns_fixture("/l400/ns/unreadable",0,0,0200);
    namespace_check("unclassifiable dentry fails closed",1001,"/l400/ns/unreadable",NULL,0,0);
    namespace_check("service hardlinks tagged object",0,"/l400/ns/tagged","/l400/ns/service-alias",2,1);
    namespace_check("service renames tagged object",0,"/l400/ns/service-alias","/l400/ns/service-moved",1,1);
    namespace_check("service unlinks tagged object",0,"/l400/ns/service-moved",NULL,0,1);
    namespace_check("service removes tagged library",0,"/l400/ns/library",NULL,3,1);
    ns_fixture("/l400/ns/container",1,1,0777);
    ns_fixture("/l400/ns/container/child",0,0,0666);
    ns_fixture("/l400/ns/container/empty",0,1,0777);
    namespace_check("library rejects file creation",1001,"/l400/ns/container/new",NULL,5,0);
    namespace_check("library rejects creation through directory fd",1001,"/l400/ns/container","new",9,0);
    namespace_check("library rejects subdirectory creation",1001,"/l400/ns/container/newdir",NULL,6,0);
    namespace_check("library rejects symbolic link creation",1001,"/l400/ns/container/sym","/l400/ns/replacement",7,0);
    namespace_check("library rejects fifo creation",1001,"/l400/ns/container/fifo",NULL,8,0);
    namespace_check("library rejects incoming rename",1001,"/l400/ns/replacement","/l400/ns/container/incoming",1,0);
    namespace_check("library rejects incoming hardlink",1001,"/l400/ns/replacement","/l400/ns/container/incoming",2,0);
    namespace_check("library rejects untagged child removal",1001,"/l400/ns/container/child",NULL,0,0);
    namespace_check("library rejects outgoing rename",1001,"/l400/ns/container/child","/l400/ns/outgoing",1,0);
    namespace_check("library rejects outgoing hardlink",1001,"/l400/ns/container/child","/l400/ns/outgoing",2,0);
    namespace_check("library rejects internal rename",1001,"/l400/ns/container/child","/l400/ns/container/moved",1,0);
    namespace_check("library rejects untagged subdirectory removal",1001,"/l400/ns/container/empty",NULL,3,0);
    namespace_check("library rejects exchange with native source",1001,"/l400/ns/replacement","/l400/ns/container/child",4,0);
    namespace_check("service creates library child",0,"/l400/ns/container/service",NULL,5,1);
    namespace_check("service removes library child",0,"/l400/ns/container/service",NULL,0,1);
    namespace_check("native file creation remains available",1001,"/l400/ns/new",NULL,5,1);
    namespace_check("native mkdir remains available",1001,"/l400/ns/newdir",NULL,6,1);
    namespace_check("native symlink remains available",1001,"/l400/ns/sym","/l400/ns/new",7,1);
    namespace_check("native fifo remains available",1001,"/l400/ns/fifo",NULL,8,1);

}
static void prepare(void) {
    ns_fixture("/l400/seed",1,1,0777);
    int source=open("/bin/busybox",O_RDONLY),dest=open(path,O_CREAT|O_EXCL|O_WRONLY,0755);
    if(source<0||dest<0)fail("prepare");
    char data[8192];ssize_t count;
    while((count=read(source,data,sizeof(data)))>0) {
        ssize_t offset=0;while(offset<count) {ssize_t n=write(dest,data+offset,count-offset);if(n<=0)fail("write");offset+=n;}
    }
    if(count<0)fail("read");
    if(fchmod(dest,0777))fail("chmod");
    close(source);close(dest);
    int meta=open("/l400/metadata",O_CREAT|O_EXCL|O_WRONLY,0777);
    if(meta<0||fchmod(meta,0777)||fchown(meta,1001,1001))fail("metadata fixture");
    close(meta);
}
int main(int argc,char **argv) {
    if(argc!=2)return 2;
    if(!strcmp(argv[1],"runtime-service")) {
        gid_t group=1001;
        if(setgroups(1,&group)||setgid(1001)||setuid(1001))fail("runtime uid");
        execl("/l400-runtime","l400-runtime","--root","/owned-catalog","--socket","/run/service/guard.sock","--kernel-status","/run/loader-status",NULL);
        fail("runtime exec");
    }
    if(!strcmp(argv[1],"guard-client")||!strcmp(argv[1],"guard-client-service")) {
        alarm(15);
        int fd=socket(AF_UNIX,SOCK_STREAM,0);if(fd<0)fail("guard socket");
        struct sockaddr_un address={.sun_family=AF_UNIX};strcpy(address.sun_path,!strcmp(argv[1],"guard-client-service")?"/run/service/guard.sock":"/run/guard.sock");
        if(connect(fd,(struct sockaddr *)&address,sizeof(address)))fail("guard connect");
        int queue_wait=!strcmp(argv[1],"guard-client-service");
        const char *request=queue_wait?
            "{\"version\":1,\"command\":\"CRTDTAQ\",\"arguments\":[\"DTAQ(QTEMP/CANCEL)\"]}":
            "{\"version\":1,\"command\":\"DSPLIBL\",\"arguments\":[]}";
        uint32_t size=htonl(strlen(request));
        if(write(fd,&size,4)!=4||write(fd,request,strlen(request))!=(ssize_t)strlen(request))fail("guard send");
        if(recv(fd,&size,4,MSG_WAITALL)!=4)fail("guard header");
        size=ntohl(size);if(size>65535)fail("guard size");
        char *reply=calloc(size+1,1);if(!reply)fail("guard memory");
        if(recv(fd,reply,size,MSG_WAITALL)!=(ssize_t)size||!strstr(reply,"CPF0000"))fail("guard response");
        free(reply);
        if(queue_wait) {
            request="{\"version\":1,\"command\":\"RCVDTAQ\",\"arguments\":[\"DTAQ(QTEMP/CANCEL)\",\"WAIT(30)\"]}";
            size=htonl(strlen(request));
            if(write(fd,&size,4)!=4||write(fd,request,strlen(request))!=(ssize_t)strlen(request))fail("guard queue send");
            struct pollfd pending={.fd=fd,.events=POLLIN};
            if(poll(&pending,1,200)!=0)fail("guard queue did not wait");
        }
        int ready=open("/run/guard-client-ready",O_CREAT|O_EXCL|O_WRONLY,0600);if(ready<0)fail("guard ready");close(ready);
        char bytes[1024];ssize_t count;
        do { count=read(fd,bytes,sizeof(bytes)); } while(count>0);
        if(count<0)fail("guard session remained active");
        close(fd);puts(queue_wait?"PASS pending queue wait cancels when loader is lost":"PASS established session closes when loader is lost");return 0;
    }
    if(!strcmp(argv[1],"hold-root")||!strcmp(argv[1],"try-root")||!strcmp(argv[1],"owned-lock")) {
        int owned=!strcmp(argv[1],"owned-lock");
        if(owned && seteuid(1001))fail("owned identity");
        int fd=open(owned?"/owned-catalog/.runtime.lock":"/l400/.runtime.lock",O_RDWR|O_CREAT|O_CLOEXEC,0600);
        if(fd<0||flock(fd,LOCK_EX|LOCK_NB))fail("root lock");
        if(!strcmp(argv[1],"hold-root")) {
            int ready=open("/run/catalog-held",O_CREAT|O_WRONLY|O_EXCL,0600);
            if(ready<0)fail("root ready");
            close(ready);
            for(;;)pause();
        }
        close(fd);
        printf("PASS %s\n",owned?"root-created lock usable by runtime uid":"loader releases startup catalog lock");
        return 0;
    }
    if(!strcmp(argv[1],"prepare-owned")) {
        if(mkdir("/owned-catalog",0700)||chown("/owned-catalog",1001,1001))fail("owned catalog");
        return 0;
    }
    if(!strcmp(argv[1],"prepare")){prepare();return 0;}
    if(!strcmp(argv[1],"detached")){check("detach restores native access",1001,42,0,1);return 0;}
    if(!strcmp(argv[1],"locked")) {
        namespace_check("startup registers existing library",1001,"/l400/seed/new",NULL,5,0);
        metadata("unconfigured root cannot forge metadata",0,"user.l400.objtype",0,0);
        metadata("inode owner cannot forge metadata",1001,"user.l400.objtype",0,0);
        metadata("unconfigured root cannot remove metadata",0,"user.l400.auth",1,0);
        metadata("fd cannot forge metadata",1001,"user.l400.auth",2,0);
        metadata("ordinary xattr remains writable",1001,"user.application",0,1);
        metadata("namespace boundary is exact",1001,"user.l400_other",0,1);
        return 0;
    }
    if(!strcmp(argv[1],"service")) {
        namespace_check("restart rebuilds parent registry",1002,"/l400/ns/container/new",NULL,5,0);
        namespace_check("non-service cannot unregister library",1002,"/l400/ns/container",NULL,10,0);
        namespace_check("service removes library tag",1001,"/l400/ns/container",NULL,10,1);
        namespace_check("removed library tag releases parent registry",1001,"/l400/ns/container/released",NULL,5,1);
        namespace_check("unconfigured root cannot unlink tagged object",0,"/l400/ns/tagged",NULL,0,0);
        namespace_check("unconfigured root cannot rename tagged object",0,"/l400/ns/tagged","/l400/ns/root-moved",1,0);
        namespace_check("unconfigured root cannot hardlink tagged object",0,"/l400/ns/tagged","/l400/ns/root-link",2,0);
        namespace_check("effective service uid renames object",1001,"/l400/ns/tagged","/l400/ns/service-object",1,1);
        namespace_check("effective service uid unlinks object",1001,"/l400/ns/service-object",NULL,0,1);
        metadata("service writes metadata",1001,"user.l400.test",0,1);
        metadata("non-service cannot write metadata",1002,"user.l400.test",0,0);
        metadata("root is not an implicit service",0,"user.l400.test",0,0);
        metadata("non-service cannot remove metadata",1002,"user.l400.test",1,0);
        metadata("service removes metadata",1001,"user.l400.test",1,1);
        check("configured service uid",1001,42,0,1);
        check("other uid remains excluded",1002,42,0,0);
        if(seteuid(1001))fail("service identity");
        attr("user.l400.objattr","INVALID");
        if(seteuid(0))fail("restore identity");
        check("service cannot bypass program format",1001,42,3,0);
        if(seteuid(1001))fail("service identity");
        attr("user.l400.objattr","ELF");
        if(seteuid(0))fail("restore identity");
        return 0;
    }
    namespace_tests();
    check("untagged native",1001,42,0,1);
    check("untagged native exec",1001,42,3,1);
    attr("user.l400.objtype","*PGM");attr("user.l400.objattr","ELF");attr("user.l400.owner_uid","2000");
    auth("*PUBLIC:*EXCLUDE");check("public exclude",1001,42,0,0);
    check("owner overrides exclude",2000,42,0,1);
    auth("UID:1001:*EXCLUDE,GID:42:*ALL,*PUBLIC:*ALL");check("private exclude overrides grants",1001,42,0,0);
    auth("UID:1001:*USE,*PUBLIC:*EXCLUDE");check("private read",1001,42,0,1);check("use cannot write",1001,42,1,0);
    check("private execute",1001,42,3,1);
    auth("GID:42:*USE,*PUBLIC:*EXCLUDE");check("supplementary group read",1001,42,0,1);check("unrelated group denied",1001,43,0,0);
    check("group use cannot write",1001,42,1,0);
    auth("GID:42:*CHANGE,*PUBLIC:*EXCLUDE");check("group change writes",1001,42,1,1);
    auth("GID:1001:*USE,*PUBLIC:*EXCLUDE");check("effective primary group",1001,43,0,1);
    auth("GID:42:*EXCLUDE,*PUBLIC:*ALL");check("group exclude overrides public",1001,42,0,0);
    auth("GID:42:*EXCLUDE,GID:1001:*USE,*PUBLIC:*EXCLUDE");check("maximum group authority",1001,42,0,1);
    auth("GID:65535:*USE,*PUBLIC:*EXCLUDE");check("maximum supplementary group count",1001,UINT32_MAX,0,1);
    auth("GID:65536:*USE,*PUBLIC:*EXCLUDE");check("absent group at upper bound",1001,UINT32_MAX,0,0);
    auth("GID:0:*USE,*PUBLIC:*EXCLUDE");check("group at lower bound",1001,UINT32_MAX,0,1);
    auth("UID:1001:*USE,GID:42:*EXCLUDE");check("private precedes group",1001,42,0,1);
    auth("UID:1001:*USEjunk,*PUBLIC:*ALL");check("authority suffix rejected",1001,42,0,0);
    auth("UID:1001:*USE,UID:1001:*ALL");check("ambiguous private authority rejected",1001,42,0,0);
    auth("*PUBLIC:*ALL,");check("malformed even for owner",2000,42,0,0);
    auth("*PUBLIC:*USE");attr("user.l400.owner_uid","4294967296");check("owner overflow rejected",1001,42,0,0);
    attr("user.l400.owner_uid","2000");attr("user.l400.objtype","*PGMX");check("type suffix rejected",1001,42,0,0);
    attr("user.l400.objtype","*FILE");check("file cannot execute",2000,42,3,0);
    attr("user.l400.objtype","*PGM");attr("user.l400.objattr","CLextra");check("owner cannot bypass format",2000,42,3,0);
    attr("user.l400.objattr","ELF");check("owner valid program",2000,42,3,1);
    char large[4098];memset(large,'X',sizeof(large)-1);large[sizeof(large)-1]=0;auth(large);check("oversized authority rejected",1001,42,0,0);
    auth("*PUBLIC:*EXCLUDE");
    printf("L400_POLICY_CHECKS=%u\n",checks);return 0;
}
