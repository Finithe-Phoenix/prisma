package dev.prismaemu.linux;

import android.content.Context;
import java.io.*;
import java.nio.file.Files;
import java.util.concurrent.TimeUnit;

// One renderer per desktop. Only the app UID can reach the private socket.
final class GuestGraphics implements AutoCloseable {
    private final Context context;
    private final File socket;
    private Process process;

    GuestGraphics(Context context, File directory) {
        this.context=context;
        socket=new File(directory,"virgl.sock");
    }

    boolean start() throws InterruptedException {
        try {
            String lib=context.getApplicationInfo().nativeLibraryDir;
            File binary=new File(lib,"libpr_virgl.so");
            if(!binary.isFile())return false;
            Files.deleteIfExists(socket.toPath());
            File link=new File(context.getFilesDir(),"virgl_test_server_android");
            Files.deleteIfExists(link.toPath());
            Files.createSymbolicLink(link.toPath(),binary.toPath());
            ProcessBuilder pb=new ProcessBuilder(link.getAbsolutePath(),
                "--socket-path",socket.getAbsolutePath(),"--use-egl-surfaceless",
                "--use-gles","--multi-clients");
            pb.environment().put("LD_LIBRARY_PATH",lib);
            pb.environment().put("TMPDIR",context.getCacheDir().getAbsolutePath());
            pb.redirectErrorStream(true);
            pb.redirectOutput(new File(context.getCacheDir(),"virgl.log"));
            process=pb.start();
            process.getOutputStream().close();
            for(int i=0;i<60 && process.isAlive();i++) {
                if(socket.exists())return true;
                Thread.sleep(40);
            }
        } catch(IOException ignored) {}
        close();
        return false;
    }

    @Override public void close() {
        if(process!=null) {
            process.destroy();
            try {
                if(!process.waitFor(2,TimeUnit.SECONDS))process.destroyForcibly().waitFor();
            } catch(InterruptedException e) {
                process.destroyForcibly();
                Thread.currentThread().interrupt();
            }
            process=null;
        }
        socket.delete();
    }
}
