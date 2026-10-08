/* CO-RE accesses are relocated against the running kernel by Aya. */
struct super_block { unsigned int s_dev; } __attribute__((preserve_access_index));
struct inode {
    unsigned long i_ino;
    struct super_block *i_sb;
} __attribute__((preserve_access_index));
struct dentry {
    struct dentry *d_parent;
    struct inode *d_inode;
} __attribute__((preserve_access_index));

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
