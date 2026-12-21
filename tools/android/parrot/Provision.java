package dev.prismaemu.linux;

import android.content.Context;
import java.io.*;
import java.nio.file.*;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.function.BooleanSupplier;

/** First boot only. Publish a complete base tree without replacing user data. */
final class Provision {
    private static void remove(Path tree) throws IOException {
        Files.walkFileTree(tree,new SimpleFileVisitor<Path>() {
            @Override public FileVisitResult visitFile(Path p,BasicFileAttributes a)throws IOException {
                Files.delete(p);
                return FileVisitResult.CONTINUE;
            }
            @Override public FileVisitResult postVisitDirectory(Path p,IOException e)throws IOException {
                if(e!=null)throw e;
                Files.delete(p);
                return FileVisitResult.CONTINUE;
            }
        });
    }

    static synchronized void ensure(Context app,File root,BooleanSupplier stopped) throws IOException,InterruptedException {
        if(Files.exists(root.toPath(), LinkOption.NOFOLLOW_LINKS)) {
            if(Files.isSymbolicLink(root.toPath()) || !new File(root,"usr/bin/bash").isFile())
                throw new IOException("Perfil incompleto. Se conserva el contenido.");
            return;
        }
        File base=app.getFilesDir();
        if(base.getUsableSpace()<900000000L)throw new IOException("Reserva al menos 900 MB para Parrot Core");
        Path staging=new File(base,".parrot-install").toPath();
        if(Files.exists(staging,LinkOption.NOFOLLOW_LINKS))remove(staging);
        Files.createDirectory(staging);
        try {
            Process tar=new ProcessBuilder("/system/bin/tar","xzf","-","-C",staging.toString())
                .redirectError(new File("/dev/null")).redirectOutput(new File("/dev/null")).start();
            try(InputStream in=app.getAssets().open("parrot.bin");OutputStream out=tar.getOutputStream()) {
                byte[] block=new byte[131072];
                int n;
                while((n=in.read(block))>0) {
                    if(stopped.getAsBoolean())throw new IOException("Preparación cancelada");
                    out.write(block,0,n);
                }
            } catch(IOException e) {
                tar.destroyForcibly().waitFor();
                throw e;
            }
            if(tar.waitFor()!=0 || !Files.isRegularFile(staging.resolve("usr/bin/bash")) ||
                !Files.isRegularFile(staging.resolve("usr/lib/os-release")))
                throw new IOException("Instalación incompleta. Reintenta desde Abrir Bash.");
            Files.move(staging,root.toPath());
        } finally {
            if(Files.exists(staging,LinkOption.NOFOLLOW_LINKS))remove(staging);
        }
    }
}
