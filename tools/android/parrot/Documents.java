package dev.prismaemu.linux;

import android.content.*;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.net.Uri;
import android.os.Binder;
import android.os.Bundle;
import java.io.*;
import java.nio.file.*;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Arrays;

/** Only explicitly shared, top-level documents, on a request from the signed Wine app. */
public final class Documents extends ContentProvider {
    private static final int LIMIT=131072;
    static File directory(Context context) throws IOException {
        File base=context.getFilesDir();
        for(String part:new String[]{"parrot","root","Compartido"}) {
            base=new File(base,part);
            if(Files.isSymbolicLink(base.toPath()))throw new IOException("Ruta incorrecta");
            if(part.equals("Compartido"))base.mkdir();
            if(!base.isDirectory())throw new IOException("Perfil no disponible");
        }
        return base;
    }

    private static boolean valid(String name) {
        return name!=null && name.matches("[\\p{L}\\p{N} _.-]{1,96}") && !name.startsWith(".")
            && !name.endsWith(".") && !name.endsWith(" ");
    }

    private static byte[] load(File file) throws IOException {
        if(!Files.exists(file.toPath(),LinkOption.NOFOLLOW_LINKS))return null;
        if(!Files.isRegularFile(file.toPath(),LinkOption.NOFOLLOW_LINKS) || file.length()>LIMIT)
            throw new IOException("Archivo no compartible");
        try(InputStream in=Files.newInputStream(file.toPath(),LinkOption.NOFOLLOW_LINKS)) {
            byte[] data=new byte[LIMIT+1];
            int total=0;
            while(total<data.length) {
                int n=in.read(data,total,data.length-total);
                if(n<0)break;
                total+=n;
            }
            if(total>LIMIT)throw new IOException("Archivo demasiado grande");
            return Arrays.copyOf(data,total);
        }
    }

    @Override public synchronized Bundle call(String method,String name,Bundle request) {
        Context context=getContext();
        int uid=Binder.getCallingUid();
        if(context==null || !"dev.prismaemu.app.wine".equals(getCallingPackage())
            || context.getPackageManager().checkSignatures(android.os.Process.myUid(),uid)!=PackageManager.SIGNATURE_MATCH)
            throw new SecurityException("Aplicación no autorizada");
        Bundle result=new Bundle();
        try {
            File dir=directory(context);
            if("list".equals(method)) {
                ArrayList<String> names=new ArrayList<>();
                String[] files=dir.list();
                if(files==null || files.length>128)throw new IOException("Máximo 128 documentos");
                for(String file:files) if(valid(file))names.add(file);
                result.putStringArrayList("names",names);
                return result;
            }
            if(!valid(name))throw new IOException("Nombre incorrecto");
            File file=new File(dir,name);
            if("get".equals(method)) {
                result.putByteArray("data",load(file));
                return result;
            }
            if(!"put".equals(method) || request==null)throw new IOException("Solicitud incorrecta");
            byte[] data=request.getByteArray("data");
            if(data==null || data.length>LIMIT)throw new IOException("Tamaño incorrecto");
            File tmp=File.createTempFile(".incoming-", ".tmp",dir);
            try {
                try(FileOutputStream out=new FileOutputStream(tmp)) {
                    out.write(data);
                    out.getFD().sync();
                }
                byte[] current=load(file);
                byte[] hash=current==null?null:MessageDigest.getInstance("SHA-256").digest(current);
                if(!Arrays.equals(request.getByteArray("previous"),hash))throw new IOException("Cambio simultáneo");
                if(!tmp.renameTo(file))throw new IOException("Fallo al guardar");
            } finally {tmp.delete();}
        } catch(Exception e) {result.putString("error",e.getMessage()==null?"Revisa el documento":e.getMessage());}
        return result;
    }
    @Override public boolean onCreate(){return true;}
    @Override public Cursor query(Uri u,String[] p,String s,String[] a,String o){return null;}
    @Override public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException();}
    @Override public int update(Uri u,ContentValues v,String s,String[] a){throw new UnsupportedOperationException();}
    @Override public int delete(Uri u,String s,String[] a){throw new UnsupportedOperationException();}
    @Override public String getType(Uri u){return null;}
}
