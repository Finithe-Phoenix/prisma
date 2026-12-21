package dev.prismaemu.linux;

import android.app.Activity;
import android.graphics.Color;
import android.graphics.Typeface;
import android.os.Bundle;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.net.InetAddress;
import android.view.KeyEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;

public final class LinuxActivity extends Activity {
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private final ArrayBlockingQueue<String> input = new ArrayBlockingQueue<>(16);
    private volatile Process child;
    private volatile boolean stopping;
    private TextView output, state;
    private EditText line;
    private ScrollView scroll;
    private Button toggle;
    private final StringBuilder transcript = new StringBuilder();
    private LinearLayout row() {
        LinearLayout view = new LinearLayout(this);
        view.setOrientation(LinearLayout.HORIZONTAL);
        return view;
    }
    private Button button(LinearLayout parent, String title, Runnable command) {
        Button b = new Button(this);
        b.setText(title);
        b.setAllCaps(false);
        b.setOnClickListener(v -> command.run());
        parent.addView(b);
        return b;
    }
    @Override public void onCreate(Bundle savedState) {
        super.onCreate(savedState);
        LinearLayout page = new LinearLayout(this);
        page.setOrientation(LinearLayout.VERTICAL);
        page.setBackgroundColor(Color.rgb(9,18,29));
        int m = (int)(16 * getResources().getDisplayMetrics().density);
        page.setPadding(m,m,m,m);
        page.setOnApplyWindowInsetsListener((v, inset) -> {
            v.setPadding(m+inset.getSystemWindowInsetLeft(),m+inset.getSystemWindowInsetTop(),
                m+inset.getSystemWindowInsetRight(),m+inset.getSystemWindowInsetBottom());
            return inset;
        });
        LinearLayout header=row();
        state=new TextView(this);
        state.setTextSize(19);
        state.setTextColor(Color.rgb(110,232,200));
        header.addView(state,new LinearLayout.LayoutParams(0,-2,1));
        button(header,"Escritorio XFCE",this::desktop);
        toggle=button(header,"Cerrar",()->{ if (child!=null) send("exit"); else if(!stopping) start(); });
        page.addView(header);
        scroll=new ScrollView(this);
        output=new TextView(this);
        output.setTextIsSelectable(true);
        output.setTypeface(Typeface.MONOSPACE);
        output.setTextSize(15);
        output.setTextColor(Color.rgb(222,235,249));
        scroll.addView(output);
        page.addView(scroll,new LinearLayout.LayoutParams(-1,0,1));
        HorizontalScrollView bar=new HorizontalScrollView(this);
        LinearLayout keys=row();
        button(keys,"Archivos",()->send("ls -la"));
        button(keys,"Inicio",()->send("cd ~"));
        button(keys,"Compartido",()->send("cd ~/Compartido && ls -la"));
        button(keys,"Sistema",()->send("cat /etc/os-release && dpkg --print-architecture"));
        button(keys,"Disco",()->send("df -h ."));
        button(keys,"Detener",()->{ if(child!=null) stop(); });
        bar.addView(keys);
        page.addView(bar);
        LinearLayout entry=row();
        line=new EditText(this);
        line.setHint("Comando de Bash");
        line.setSingleLine(true);
        line.setInputType(android.text.InputType.TYPE_CLASS_TEXT | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        line.setImeOptions(EditorInfo.IME_ACTION_SEND);
        line.setOnEditorActionListener((v, id, key) -> {
            if (id==EditorInfo.IME_ACTION_SEND || (key!=null && key.getKeyCode()==KeyEvent.KEYCODE_ENTER)) {
                if(key==null || key.getAction()==KeyEvent.ACTION_DOWN) submit();
                return true;
            }
            return false;
        });
        entry.addView(line,new LinearLayout.LayoutParams(0,-2,1));
        button(entry,"Enviar",this::submit);
        page.addView(entry);
        setContentView(page);
        android.content.pm.ShortcutManager manager=getSystemService(android.content.pm.ShortcutManager.class);
        if(getSystemService(android.os.UserManager.class).isUserUnlocked() && manager.getDynamicShortcuts().isEmpty()) {
            android.content.pm.ShortcutInfo desktop=new android.content.pm.ShortcutInfo.Builder(this,"xfce")
                .setShortLabel("Escritorio XFCE")
                .setIcon(android.graphics.drawable.Icon.createWithResource(this,android.R.drawable.ic_menu_view))
                .setIntent(new android.content.Intent(this,DesktopActivity.class).setAction(android.content.Intent.ACTION_VIEW))
                .build();
            manager.setDynamicShortcuts(java.util.Collections.singletonList(desktop));
        }
        start();
    }
    private void desktop() {
        File base=new File(getFilesDir(),"parrot/usr/bin");
        boolean ready=true;
        for(String command:new String[]{"Xvfb","xfdesktop","xfwm4","xfce4-panel","xdotool","thunar","mousepad"})
            ready &= new File(base,command).isFile();
        if(ready) {
            startActivity(new android.content.Intent(this,DesktopActivity.class));
        } else if(child!=null) {
            new android.app.AlertDialog.Builder(this)
                .setTitle("Preparar escritorio XFCE")
                .setMessage("Se descargarán paquetes de Parrot. Reserva 2 GB y mantén abierta la terminal sin otra orden en curso.")
                .setPositiveButton("Instalar",(dialog,which)->send(
                    "export DEBIAN_FRONTEND=noninteractive; dpkg --configure -a && apt-get update && "+
                    "apt-get -y --no-remove --no-install-recommends install xvfb xauth xdotool x11-utils xfce4-panel xfwm4 xfdesktop4 xfce4-settings xfce4-session thunar xfce4-terminal dbus-x11 fonts-dejavu-core mousepad locales "+
                    "&& localedef -i es_MX -f UTF-8 es_MX.UTF-8 && echo 'XFCE listo. Pulsa Escritorio XFCE.'"))
                .setNegativeButton("Cancelar",null).show();
        } else Toast.makeText(this,"Espera a que se abra Bash",Toast.LENGTH_SHORT).show();
    }

    private void submit() {
        String command=line.getText().toString();
        if(send(command)) line.setText("");
    }
    private boolean send(String command) {
        if(child==null || stopping || command.length()>4096 || !input.offer(command)) {
            Toast.makeText(this,"Terminal ocupada o cerrada",Toast.LENGTH_SHORT).show();
            return false;
        }
        return true;
    }
    private void stop() {
        stopping=true;
        Process p=child;
        if(p!=null) p.destroy();
    }
    private final StringBuilder pending = new StringBuilder();
    private boolean scheduled;
    private static void append(StringBuilder buf, String text) {
        buf.append(text);
        if(buf.length()>32768) buf.delete(0,buf.length()-32768);
    }
    private void display(String chunk) {
        synchronized(pending) {
            append(pending,chunk.replace("\r",""));
            if(scheduled) return;
            scheduled=true;
        }
        runOnUiThread(()->{
            if(isDestroyed())return;
            synchronized(pending) {
                append(transcript,pending.toString());
                pending.setLength(0);
                scheduled=false;
            }
            output.setText(transcript);
            scroll.post(()->scroll.fullScroll(View.FOCUS_DOWN));
        });
    }
    private void start() {
        toggle.setEnabled(false);
        state.setText("Prisma Linux   /   Preparando Parrot");
        stopping=false;
        input.clear();
        transcript.setLength(0);
        output.setText("");
        worker.execute(this::run);
    }
    private void network(File root) throws IOException {
        ConnectivityManager cm=getSystemService(ConnectivityManager.class);
        LinkProperties props=cm.getLinkProperties(cm.getActiveNetwork());
        StringBuilder servers=new StringBuilder();
        if(props!=null && !props.isPrivateDnsActive()) {
            for(InetAddress address:props.getDnsServers()) {
                if(!address.isLinkLocalAddress()) {
                    servers.append("nameserver ").append(address.getHostAddress()).append("\n");
                }
            }
        }
        if(servers.length()==0) display("DNS de la red no disponible para Linux. Modo local.\n");
        File etc=new File(root,"etc");
        if(Files.isSymbolicLink(etc.toPath())) throw new IOException("Directorio de red inválido");
        File tmp=File.createTempFile("resolver-", ".new",etc);
        try {
            Files.write(tmp.toPath(), servers.toString().getBytes(StandardCharsets.US_ASCII));
            Files.move(tmp.toPath(),new File(etc,"resolv.conf").toPath(),StandardCopyOption.REPLACE_EXISTING);
        } finally { tmp.delete(); }
    }
    private void run() {
        Thread writer=null;
        try {
            File root=new File(getFilesDir(),"parrot");
            if(!root.exists()) display("Extrayendo Parrot ARM64 en la tableta. El primer inicio puede tardar un minuto.\n");
            Provision.ensure(this,root,()->stopping);
            network(root);
            Documents.directory(this);
            Process process=Parrot.start(root,getApplicationInfo().nativeLibraryDir,
                "/usr/bin/script","-qefc",
                "cat /etc/os-release | head -n 3; dpkg --print-architecture; pwd; exec bash --noprofile --norc -i","/dev/null");
            child=process;
            if(stopping) process.destroy();
            runOnUiThread(()->{
                state.setText("Prisma Linux   /   Parrot   ·   ARM64");
                toggle.setText("Cerrar");
                toggle.setEnabled(true);
            });
            writer=new Thread(()->{
                try(BufferedWriter sink=new BufferedWriter(new OutputStreamWriter(process.getOutputStream(),StandardCharsets.UTF_8))) {
                    while(!stopping) {
                        String command=input.take();
                        sink.write(command);
                        sink.newLine();
                        sink.flush();
                    }
                } catch(InterruptedException e) { Thread.currentThread().interrupt(); }
                catch(IOException ignored) { process.destroy(); }
            },"prisma-linux-stdin");
            writer.start();
            try(Reader reader=new InputStreamReader(process.getInputStream(),StandardCharsets.UTF_8)) {
                char[] buffer=new char[4096];
                int n;
                while((n=reader.read(buffer))>0) display(new String(buffer,0,n));
            }
            display("\nSalida "+process.waitFor()+"\n");
        } catch(IOException e) { display(e.getMessage()+"\n"); }
        catch(InterruptedException e) { Thread.currentThread().interrupt(); }
        finally {
            Process p=child;
            if(p!=null) {
                p.destroy();
                try {
                    if(!p.waitFor(3,TimeUnit.SECONDS)) p.destroyForcibly().waitFor();
                    p.getErrorStream().close();
                    p.getOutputStream().close();
                } catch(IOException ignored) {}
                catch(InterruptedException e) { Thread.currentThread().interrupt(); }
            }
            if(writer!=null) {
                writer.interrupt();
                try {writer.join();} catch(InterruptedException e) {Thread.currentThread().interrupt();}
            }
            child=null;
            runOnUiThread(()->{
                stopping=false;
                state.setText("Prisma Linux   /   Sesión cerrada");
                toggle.setText("Abrir Bash");
                toggle.setEnabled(true);
            });
        }
    }
    @Override public void onDestroy() {
        stop();
        worker.shutdown();
        super.onDestroy();
    }
}
