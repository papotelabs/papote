//! `wasi:filesystem/types` `descriptor` methods of [`Fs`]: each is wasmtime-wasi's, called
//! unchanged; those that open or change an entry by path are watched ([`Fs::note`]).

use super::*;

impl HostDescriptor for Fs<'_> {
    async fn open_at(
        &mut self,
        fd: Resource<Descriptor>,
        path_flags: types::PathFlags,
        path: String,
        oflags: types::OpenFlags,
        flags: types::DescriptorFlags,
    ) -> FsResult<Resource<Descriptor>> {
        let base = self.place(&fd);
        let access = open_access(oflags, flags);
        if access == FileAccess::Write
            && let Some(refused) = self.protect(base.as_ref(), &path, false)
        {
            return refused;
        }
        let opened =
            HostDescriptor::open_at(&mut self.view, fd, path_flags, path.clone(), oflags, flags)
                .await;
        self.note(base.as_ref(), &path, access, &opened, true);
        if let (Ok(new), Some(base)) = (&opened, base) {
            let host = host_path(&base.host, &path);
            self.places.insert(
                new.rep(),
                Place {
                    root: base.root,
                    host,
                },
            );
        }
        opened
    }

    fn drop(&mut self, fd: Resource<Descriptor>) -> wasmtime::Result<()> {
        self.places.remove(&fd.rep());
        HostDescriptor::drop(&mut self.view, fd)
    }

    async fn create_directory_at(
        &mut self,
        fd: Resource<Descriptor>,
        path: String,
    ) -> FsResult<()> {
        let base = self.place(&fd);
        if let Some(refused) = self.protect(base.as_ref(), &path, false) {
            return refused;
        }
        let done = HostDescriptor::create_directory_at(&mut self.view, fd, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Write, &done, true);
        done
    }

    async fn remove_directory_at(
        &mut self,
        fd: Resource<Descriptor>,
        path: String,
    ) -> FsResult<()> {
        let base = self.place(&fd);
        if let Some(refused) = self.protect(base.as_ref(), &path, true) {
            return refused;
        }
        let done = HostDescriptor::remove_directory_at(&mut self.view, fd, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Write, &done, true);
        done
    }

    async fn unlink_file_at(&mut self, fd: Resource<Descriptor>, path: String) -> FsResult<()> {
        let base = self.place(&fd);
        if let Some(refused) = self.protect(base.as_ref(), &path, true) {
            return refused;
        }
        let done = HostDescriptor::unlink_file_at(&mut self.view, fd, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Write, &done, true);
        done
    }

    async fn rename_at(
        &mut self,
        fd: Resource<Descriptor>,
        old_path: String,
        new_fd: Resource<Descriptor>,
        new_path: String,
    ) -> FsResult<()> {
        let (old_base, new_base) = (self.place(&fd), self.place(&new_fd));
        if let Some(refused) = self
            .protect(old_base.as_ref(), &old_path, true)
            .or_else(|| self.protect(new_base.as_ref(), &new_path, true))
        {
            return refused;
        }
        let done = HostDescriptor::rename_at(
            &mut self.view,
            fd,
            old_path.clone(),
            new_fd,
            new_path.clone(),
        )
        .await;
        self.note(old_base.as_ref(), &old_path, FileAccess::Write, &done, true);
        self.note(new_base.as_ref(), &new_path, FileAccess::Write, &done, true);
        done
    }

    async fn symlink_at(
        &mut self,
        fd: Resource<Descriptor>,
        src_path: String,
        dest_path: String,
    ) -> FsResult<()> {
        let base = self.place(&fd);
        if let Some(refused) = self.protect(base.as_ref(), &dest_path, false) {
            return refused;
        }
        let done =
            HostDescriptor::symlink_at(&mut self.view, fd, src_path, dest_path.clone()).await;
        self.note(base.as_ref(), &dest_path, FileAccess::Write, &done, true);
        done
    }

    async fn link_at(
        &mut self,
        fd: Resource<Descriptor>,
        old_path_flags: types::PathFlags,
        old_path: String,
        new_fd: Resource<Descriptor>,
        new_path: String,
    ) -> FsResult<()> {
        let base = self.place(&new_fd);
        // A hard link to a protected file would write it through the new name.
        if let Some(refused) = self
            .protect(self.place(&fd).as_ref(), &old_path, false)
            .or_else(|| self.protect(base.as_ref(), &new_path, false))
        {
            return refused;
        }
        let done = HostDescriptor::link_at(
            &mut self.view,
            fd,
            old_path_flags,
            old_path,
            new_fd,
            new_path.clone(),
        )
        .await;
        self.note(base.as_ref(), &new_path, FileAccess::Write, &done, true);
        done
    }

    async fn set_times_at(
        &mut self,
        fd: Resource<Descriptor>,
        path_flags: types::PathFlags,
        path: String,
        atim: types::NewTimestamp,
        mtim: types::NewTimestamp,
    ) -> FsResult<()> {
        let base = self.place(&fd);
        if let Some(refused) = self.protect(base.as_ref(), &path, false) {
            return refused;
        }
        let done =
            HostDescriptor::set_times_at(&mut self.view, fd, path_flags, path.clone(), atim, mtim)
                .await;
        self.note(base.as_ref(), &path, FileAccess::Write, &done, false);
        done
    }

    async fn stat_at(
        &mut self,
        fd: Resource<Descriptor>,
        path_flags: types::PathFlags,
        path: String,
    ) -> FsResult<types::DescriptorStat> {
        let base = self.place(&fd);
        let stat = HostDescriptor::stat_at(&mut self.view, fd, path_flags, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Read, &stat, false);
        stat
    }

    async fn readlink_at(&mut self, fd: Resource<Descriptor>, path: String) -> FsResult<String> {
        let base = self.place(&fd);
        let link = HostDescriptor::readlink_at(&mut self.view, fd, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Read, &link, false);
        link
    }

    async fn metadata_hash_at(
        &mut self,
        fd: Resource<Descriptor>,
        path_flags: types::PathFlags,
        path: String,
    ) -> FsResult<types::MetadataHashValue> {
        let base = self.place(&fd);
        let hash =
            HostDescriptor::metadata_hash_at(&mut self.view, fd, path_flags, path.clone()).await;
        self.note(base.as_ref(), &path, FileAccess::Read, &hash, false);
        hash
    }

    // Calls on a descriptor already opened: its open was reported; passed on as they are.

    async fn advise(
        &mut self,
        fd: Resource<Descriptor>,
        offset: types::Filesize,
        len: types::Filesize,
        advice: types::Advice,
    ) -> FsResult<()> {
        HostDescriptor::advise(&mut self.view, fd, offset, len, advice).await
    }

    async fn sync_data(&mut self, fd: Resource<Descriptor>) -> FsResult<()> {
        HostDescriptor::sync_data(&mut self.view, fd).await
    }

    async fn get_flags(&mut self, fd: Resource<Descriptor>) -> FsResult<types::DescriptorFlags> {
        HostDescriptor::get_flags(&mut self.view, fd).await
    }

    async fn get_type(&mut self, fd: Resource<Descriptor>) -> FsResult<types::DescriptorType> {
        HostDescriptor::get_type(&mut self.view, fd).await
    }

    async fn set_size(&mut self, fd: Resource<Descriptor>, size: types::Filesize) -> FsResult<()> {
        HostDescriptor::set_size(&mut self.view, fd, size).await
    }

    async fn set_times(
        &mut self,
        fd: Resource<Descriptor>,
        atim: types::NewTimestamp,
        mtim: types::NewTimestamp,
    ) -> FsResult<()> {
        HostDescriptor::set_times(&mut self.view, fd, atim, mtim).await
    }

    async fn read(
        &mut self,
        fd: Resource<Descriptor>,
        len: types::Filesize,
        offset: types::Filesize,
    ) -> FsResult<(Vec<u8>, bool)> {
        HostDescriptor::read(&mut self.view, fd, len, offset).await
    }

    async fn write(
        &mut self,
        fd: Resource<Descriptor>,
        buf: Vec<u8>,
        offset: types::Filesize,
    ) -> FsResult<types::Filesize> {
        HostDescriptor::write(&mut self.view, fd, buf, offset).await
    }

    async fn read_directory(
        &mut self,
        fd: Resource<Descriptor>,
    ) -> FsResult<Resource<DirectoryEntryStream>> {
        HostDescriptor::read_directory(&mut self.view, fd).await
    }

    async fn sync(&mut self, fd: Resource<Descriptor>) -> FsResult<()> {
        HostDescriptor::sync(&mut self.view, fd).await
    }

    async fn stat(&mut self, fd: Resource<Descriptor>) -> FsResult<types::DescriptorStat> {
        HostDescriptor::stat(&mut self.view, fd).await
    }

    fn read_via_stream(
        &mut self,
        fd: Resource<Descriptor>,
        offset: types::Filesize,
    ) -> FsResult<Resource<DynInputStream>> {
        HostDescriptor::read_via_stream(&mut self.view, fd, offset)
    }

    fn write_via_stream(
        &mut self,
        fd: Resource<Descriptor>,
        offset: types::Filesize,
    ) -> FsResult<Resource<DynOutputStream>> {
        HostDescriptor::write_via_stream(&mut self.view, fd, offset)
    }

    fn append_via_stream(
        &mut self,
        fd: Resource<Descriptor>,
    ) -> FsResult<Resource<DynOutputStream>> {
        HostDescriptor::append_via_stream(&mut self.view, fd)
    }

    async fn is_same_object(
        &mut self,
        a: Resource<Descriptor>,
        b: Resource<Descriptor>,
    ) -> wasmtime::Result<bool> {
        HostDescriptor::is_same_object(&mut self.view, a, b).await
    }

    async fn metadata_hash(
        &mut self,
        fd: Resource<Descriptor>,
    ) -> FsResult<types::MetadataHashValue> {
        HostDescriptor::metadata_hash(&mut self.view, fd).await
    }
}
