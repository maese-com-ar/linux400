/* CO-RE accesses are relocated against the running kernel by Aya. */
struct super_block { unsigned int s_dev; } __attribute__((preserve_access_index));
struct inode {
    unsigned long i_ino;
    unsigned int i_nlink;
    struct super_block *i_sb;
} __attribute__((preserve_access_index));
struct dentry {
    struct dentry *d_parent;
    struct inode *d_inode;
} __attribute__((preserve_access_index));
struct cred;
struct file {
    struct inode *f_inode;
    const struct cred *f_cred;
} __attribute__((preserve_access_index));
struct iattr {
    unsigned int ia_valid;
    struct file *ia_file;
} __attribute__((preserve_access_index));

__attribute__((always_inline))
int l400_file_key(struct file *file, unsigned long long *key)
{
    struct inode *inode = file->f_inode;
    if (!inode || !inode->i_sb)
        return -1;
    key[0] = inode->i_ino;
    key[1] = inode->i_sb->s_dev;
    return 0;
}

__attribute__((always_inline))
unsigned long long l400_file_inode(struct file *file)
{
    return (unsigned long long)file->f_inode;
}

__attribute__((always_inline))
int l400_retired_key(struct inode *inode, unsigned long long *key)
{
    if (!inode || inode->i_nlink || !inode->i_sb)
        return -1;
    key[0] = inode->i_ino;
    key[1] = inode->i_sb->s_dev;
    return 0;
}

__attribute__((always_inline))
int l400_file_credentials(struct file *file, unsigned long long cred)
{
    /* The VFS holds f_cred for the lifetime of this open description. */
    return (unsigned long long)file->f_cred == cred;
}

__attribute__((always_inline))
struct file *l400_size_change(struct iattr *attr)
{
    /* Require ATTR_FILE and ATTR_SIZE, never accept chmod/chown here. */
    if ((attr->ia_valid & ((1U << 13) | 15)) != ((1U << 13) | 8))
        return (struct file *)0;
    return attr->ia_file;
}

__attribute__((always_inline))
unsigned long long l400_next_epoch(unsigned long long *sequence)
{
    /* 0 means native, 1 is the loader's initial snapshot. */
    return __sync_fetch_and_add(sequence, 1) + 2;
}

__attribute__((always_inline))
int l400_dentry_key(struct dentry *entry, unsigned long long *key, int parent)
{
    if (parent)
        entry = entry->d_parent;
    if (!entry)
        return -1;
    struct inode *inode = entry->d_inode;
    if (!inode)
        return -1;
    struct super_block *sb = inode->i_sb;
    if (!sb)
        return -1;
    key[0] = inode->i_ino;
    key[1] = sb->s_dev;
    return 0;
}
