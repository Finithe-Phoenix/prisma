package dev.prismaemu.linux;

import android.os.FileObserver;
import android.system.Os;
import android.system.OsConstants;
import android.system.ErrnoException;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.function.Consumer;

final class WebLink extends FileObserver implements AutoCloseable {
    private final File request;
    private final Consumer<String> open;

    WebLink(File directory,Consumer<String> open) {
        super(directory,MOVED_TO);
        this.request=new File(directory,"web.request");
        this.open=open;
        startWatching();
    }

    @Override public void onEvent(int event,String name) {
        if(!"web.request".equals(name))return;
        try {
            FileDescriptor fd=Os.open(request.getPath(),OsConstants.O_RDONLY |
                OsConstants.O_NOFOLLOW | OsConstants.O_NONBLOCK | OsConstants.O_CLOEXEC,0);
            try {
                android.system.StructStat st=Os.fstat(fd);
                if(!OsConstants.S_ISREG(st.st_mode) || st.st_size<1 || st.st_size>4096)return;
                byte[] bytes=new byte[(int)st.st_size];
                int pos=0;
                while(pos<bytes.length) {
                    int count=Os.read(fd,bytes,pos,bytes.length-pos);
                    if(count<=0)return;
                    pos+=count;
                }
                String url=new String(bytes,StandardCharsets.UTF_8);
                if(WebActivity.allowed(url)) open.accept(url);
            } finally {Os.close(fd);}
        } catch(ErrnoException | IOException ignored) {
            // Requests can disappear when the desktop shuts down.
        } finally {request.delete();}
    }

    @Override public void close() {stopWatching();request.delete();}
}
