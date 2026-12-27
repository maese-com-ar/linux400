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
#include <sys/ioctl.h>
#include <sys/mman.h>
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
static int ns_dir(const char *name) {
    int fd=open(name,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC);
    if(fd<0)fail("namespace directory");
    return fd;
}
static void ns_fixture(const char *parent,const char *name,int tagged,int directory,mode_t mode) {
    /* The guest mounts /l400 as root:root 0755. Keep the entry there until
       fully initialized, since the test directories allow ordinary writers. */
    const char *stage=".namespace-fixture";
    int root=ns_dir("/l400"),target=ns_dir(parent),fd;
    struct stat info;
    if(fstat(root,&info))fail("namespace root stat");
    if(info.st_uid!=geteuid() || (info.st_mode&0022)) {
        errno=EPERM;
        fail("unsafe namespace root");
    }
    if(directory) {
        if(mkdirat(root,stage,0700))fail("namespace mkdir");
        fd=openat(root,stage,O_RDONLY|O_DIRECTORY|O_NOFOLLOW|O_CLOEXEC);
    } else {
        fd=openat(root,stage,O_CREAT|O_EXCL|O_WRONLY|O_NOFOLLOW|O_CLOEXEC,0600);
    }
    if(fd<0)fail("namespace create");
    if(tagged) {
        if(fsetxattr(fd,"user.l400.objtype",directory?"*LIB":"*PGM",4,0)||
           fsetxattr(fd,"user.l400.owner_uid","1001",4,0)||
           fsetxattr(fd,"user.l400.auth","*PUBLIC:*ALL",strlen("*PUBLIC:*ALL"),0))fail("namespace tag");
    }
    if(fchown(fd,1001,1001)||fchmod(fd,mode))fail("namespace permissions");
    if(renameat2(root,stage,target,name,RENAME_NOREPLACE))fail("namespace publish");
    if(close(fd)||close(target)||close(root))fail("namespace close");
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
    ns_fixture("/l400/ns","tagged",1,0,0666);
    ns_fixture("/l400/ns","native",0,0,0666);
    ns_fixture("/l400/ns","library",1,1,0777);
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
    ns_fixture("/l400/ns","replacement",0,0,0666);
    namespace_check("native replacement remains available",1001,"/l400/ns/moved","/l400/ns/replacement",1,1);
    ns_fixture("/l400/ns","directory",0,1,0777);
    namespace_check("native directory removal remains available",1001,"/l400/ns/directory",NULL,3,1);
    if(symlink("/l400/ns/tagged","/l400/ns/symlink"))fail("namespace symlink");
    namespace_check("unlink symlink does not touch tagged target",1001,"/l400/ns/symlink",NULL,0,1);
    ns_fixture("/l400/ns","unreadable",0,0,0200);
    namespace_check("proven native unreadable file follows directory rights",1001,"/l400/ns/unreadable",NULL,0,1);
    namespace_check("unclassifiable dentry fails closed",1001,"/l400/ns/unknown",NULL,0,0);
    ns_fixture("/l400/ns","protected",1,0,0200);
    namespace_check("tagging expires earlier native classification",1001,"/l400/ns/protected",NULL,0,0);
    namespace_check("service hardlinks tagged object",0,"/l400/ns/tagged","/l400/ns/service-alias",2,1);
    namespace_check("service renames tagged object",0,"/l400/ns/service-alias","/l400/ns/service-moved",1,1);
    namespace_check("service unlinks tagged object",0,"/l400/ns/service-moved",NULL,0,1);
    namespace_check("service removes tagged library",0,"/l400/ns/library",NULL,3,1);
    ns_fixture("/l400/ns","container",1,1,0777);
    ns_fixture("/l400/ns/container","child",0,0,0666);
    ns_fixture("/l400/ns/container","empty",0,1,0777);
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
static const char *record="/l400/handle-test";
static void require(int ok, const char *what) {
    if (!ok) { fprintf(stderr, "FAIL %s (%s)\n", what, strerror(errno)); exit(1); }
    printf("PASS %s\n", what); fflush(stdout);
}
static void sync_signal(int socket) {
    if (write(socket, "x", 1) != 1) fail("sync signal");
}
static void sync_wait(int socket) {
    char c;
    if (read(socket, &c, 1) != 1 || c != 'x') fail("sync wait");
}
static void change_access(const char *rule) {
    if (setxattr(record, "user.l400.auth", rule, strlen(rule), 0)) fail("record grant");
}
static void send_descriptor(int channel, int file) {
    char byte = 'F';
    struct iovec iov = {&byte, 1};
    union { struct cmsghdr alignment; char data[CMSG_SPACE(sizeof(int))]; } control = {0};
    struct msghdr message = {.msg_iov=&iov, .msg_iovlen=1, .msg_control=control.data,
                             .msg_controllen=sizeof(control.data)};
    struct cmsghdr *cmsg = CMSG_FIRSTHDR(&message);
    cmsg->cmsg_level = SOL_SOCKET;
    cmsg->cmsg_type = SCM_RIGHTS;
    cmsg->cmsg_len = CMSG_LEN(sizeof(int));
    memcpy(CMSG_DATA(cmsg), &file, sizeof(int));
    if (sendmsg(channel, &message, 0) != 1) fail("send file");
}
static void receive_descriptor(int channel, int expected) {
    char byte;
    struct iovec iov = {&byte, 1};
    union { struct cmsghdr alignment; char data[CMSG_SPACE(sizeof(int))]; } control = {0};
    struct msghdr message = {.msg_iov=&iov, .msg_iovlen=1, .msg_control=control.data,
                             .msg_controllen=sizeof(control.data)};
    if (recvmsg(channel, &message, 0) != 1 || byte != 'F') fail("receive file");
    struct cmsghdr *cmsg = CMSG_FIRSTHDR(&message);
    if (!expected) {
        require(!cmsg && (message.msg_flags & MSG_CTRUNC),
                "service descriptor transfer to an ordinary job is denied");
        return;
    }
    require(cmsg && cmsg->cmsg_level == SOL_SOCKET && cmsg->cmsg_type == SCM_RIGHTS,
            "unmanaged descriptor transfer still works");
    int received;
    memcpy(&received, CMSG_DATA(cmsg), sizeof(received));
    close(received);
}
static void lifetime_tests(void) {
    pid_t child = fork();
    if (child < 0) fail("credentials fork");
    if (child == 0) {
        if (setegid(1001) || seteuid(1001)) fail("first identity");
        int fd = open(record, O_RDONLY);
        if (fd < 0) fail("receiver open");
        if (seteuid(0) || setgroups(0, NULL) || seteuid(1001)) fail("second identity");
        char data;
        require(read(fd, &data, 1) < 0 && errno == EACCES,
                "new credentials require a fresh open even for the same effective uid");
        close(fd);
        fd = open(record, O_RDONLY);
        require(fd >= 0 && read(fd, &data, 1) == 1, "fresh authorization permits same UID with new groups");
        _exit(0);
    }
    int status;
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status)) fail("new credentials");
    // More lifetimes than the positive catalog capacity, only one live at a time.
    for (unsigned i=0; i<65540; ++i) {
        const char *name = "/l400/ns/transient";
        if (mkdir(name, 0700) || setxattr(name, "user.l400.objtype", "*LIB", 4, 0) || rmdir(name))
            fail("transient library");
    }
    require(1, "retired libraries release registry capacity beyond 65536 creations");
    namespace_check("registry churn preserves seeded protected parents",1001,"/l400/seed/new",NULL,5,0);
}
static void handle_tests(void) {
    const char *grant = "UID:1001:*CHANGE,*PUBLIC:*EXCLUDE";
    int pair[2], status;
    if (socketpair(AF_UNIX, SOCK_STREAM, 0, pair)) fail("sync pair");
    ns_fixture("/l400", "handle-test", 0, 0, 0666);
    int parent = open(record, O_RDWR);
    if (parent < 0) fail("service open");
    pid_t child = fork();
    if (child < 0) fail("handle fork");
    if (child == 0) {
        close(pair[0]);
        if (setgroups(0, NULL) || setgid(1001) || setuid(1001)) fail("drop identity");
        int before = open(record, O_RDWR);
        char data;
        if (before < 0 || write(before, "a", 1) != 1) fail("native open");
        sync_signal(pair[1]);
        sync_wait(pair[1]);
        receive_descriptor(pair[1], 0);
        receive_descriptor(pair[1], 1);
        require(pread(before, &data, 1, 0) < 0 && errno == EACCES,
                "tagging invalidates pre-existing native descriptor");
        require(pread(parent, &data, 1, 0) < 0 && errno == EACCES,
                "service descriptor does not confer service privilege");
        int fd = open(record, O_RDWR);
        require(fd >= 0 && pwrite(fd, "b", 1, 0) == 1 && pread(fd, &data, 1, 0) == 1 && data == 'b',
                "authorized descriptor supports repeated IO before revocation");
        char value[64];
        require(getxattr(record, "user.l400.data_area", value, sizeof(value)) < 0 && errno == EACCES,
                "ordinary path cannot expose data stored in private attributes");
        require(fgetxattr(fd, "user.l400.auth", value, sizeof(value)) < 0 && errno == EACCES,
                "ordinary descriptor cannot disclose the authority projection");
        require(fgetxattr(fd, "user.native", value, sizeof(value)) == 2 && !memcmp(value, "OK", 2),
                "ordinary attributes on the same inode remain readable");
        require(ftruncate(fd, 12) == 0, "authorized size change through file descriptor");
        require(fchmod(fd, 0777) < 0 && errno == EACCES, "native owner cannot change protected mode");
        require(truncate(record, 0) < 0 && errno == EACCES, "raw path truncation is service only");
        require(mmap(NULL, 4096, PROT_READ, MAP_PRIVATE, fd, 0) == MAP_FAILED && errno == EACCES,
                "ordinary mapping cannot retain direct access across a revocation");
        require(mmap(NULL, 4096, PROT_WRITE, MAP_SHARED, fd, 0) == MAP_FAILED && errno == EACCES,
                "shared mapping cannot keep writing after revocation");
        sync_signal(pair[1]);
        sync_wait(pair[1]);
        require(pread(fd, &data, 1, 0) < 0 && errno == EACCES, "read on revoked descriptor denied");
        require(pwrite(fd, "x", 1, 0) < 0 && errno == EACCES, "write on revoked descriptor denied");
        require(ftruncate(fd, 0) < 0 && errno == EACCES, "truncate on revoked descriptor denied");
        require(flock(fd, LOCK_EX | LOCK_NB) < 0 && errno == EACCES, "lock on revoked descriptor denied");
        int avail;
        require(ioctl(fd, FIONREAD, &avail) < 0 && errno == EACCES, "ioctl on revoked descriptor denied");
        require(open(record, O_RDONLY) < 0 && errno == EACCES, "new open after revocation denied");
        sync_signal(pair[1]);
        sync_wait(pair[1]);
        require(pread(fd, &data, 1, 0) < 0 && errno == EACCES, "regrant does not reactivate stale descriptor");
        close(fd);
        fd = open(record, O_RDWR);
        require(fd >= 0 && pread(fd, &data, 1, 0) == 1 && data == 'b',
                "reopening after grant reads the original data");
        sync_signal(pair[1]);
        sync_wait(pair[1]);
        require(pread(fd, &data, 1, 0) < 0 && errno == EACCES,
                "removing authority metadata expires the open description");
        _exit(0);
    }
    close(pair[1]);
    sync_wait(pair[0]);
    if (setxattr(record, "user.l400.owner_uid", "2000", 4, 0) ||
        setxattr(record, "user.native", "OK", 2, 0) ||
        setxattr(record, "user.l400.data_area", "SYNTHETIC", 9, 0) ||
        setxattr(record, "user.l400.objtype", "*FILE", 5, 0)) fail("tag record");
    char observed[16];
    require(getxattr(record, "user.l400.data_area", observed, sizeof(observed)) == 9 &&
            !memcmp(observed, "SYNTHETIC", 9), "service reads reserved payload for mediation");
    change_access(grant);
    sync_signal(pair[0]);
    send_descriptor(pair[0], parent);
    int ordinary = open("/bin/busybox", O_RDONLY);
    if (ordinary < 0) fail("ordinary descriptor");
    send_descriptor(pair[0], ordinary);
    close(ordinary);
    sync_wait(pair[0]);
    change_access("UID:1001:*EXCLUDE,*PUBLIC:*ALL");
    sync_signal(pair[0]);sync_wait(pair[0]);
    change_access(grant);
    sync_signal(pair[0]);sync_wait(pair[0]);
    if (removexattr(record, "user.l400.auth")) fail("remove grant");
    sync_signal(pair[0]);
    if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status)) fail("handle test");
    change_access(grant);
    struct stat meta;
    require(fstat(parent, &meta) == 0 && meta.st_size == 12 && (meta.st_mode & 0777) == 0666,
            "revoked IO leaves data size and permissions intact");
    close(pair[0]);
    close(parent);
}
static void prepare(void) {
    if(mkdir("/l400/ns",0777)||chmod("/l400/ns",0777))fail("namespace root");
    ns_fixture("/l400/ns","unknown",0,0,0200);
    ns_fixture("/l400","seed",1,1,0777);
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
    handle_tests();
    lifetime_tests();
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
    const char *objects[] = {"*FILE", "*USRPRF", "*LIB", "*DTAQ", "*CMD", "*SRVPGM", "*OUTQ",
                             "*JOBQ", "*SPLF", "*AUTL", "*SAVF", "*MSGQ", "*SBSD", "*DTAARA",
                             "*JOBD", "*CLS", "*RTGE", "*MSGF", "*MODULE", "*MENU"};
    for (size_t i=0; i<sizeof(objects)/sizeof(objects[0]); ++i) {
        char label[96];
        attr("user.l400.objtype", objects[i]);
        snprintf(label, sizeof(label), "%s permits authorized open", objects[i]);
        check(label, 1001, 42, 0, 1);
        snprintf(label, sizeof(label), "%s rejects native execution even for owner", objects[i]);
        check(label, 2000, 42, 3, 0);
    }
    attr("user.l400.objtype","*FILE");check("file cannot execute",2000,42,3,0);
    attr("user.l400.objtype","*PGM");attr("user.l400.objattr","CLextra");check("owner cannot bypass format",2000,42,3,0);
    attr("user.l400.objattr","ELF");check("owner valid program",2000,42,3,1);
    char large[4098];memset(large,'X',sizeof(large)-1);large[sizeof(large)-1]=0;auth(large);check("oversized authority rejected",1001,42,0,0);
    auth("*PUBLIC:*EXCLUDE");
    printf("L400_POLICY_CHECKS=%u\n",checks);return 0;
}
