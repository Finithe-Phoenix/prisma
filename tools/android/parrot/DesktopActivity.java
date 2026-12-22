package dev.prismaemu.linux;

import android.app.Activity;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;

public final class DesktopActivity extends Activity {
    private static final AtomicBoolean inUse=new AtomicBoolean();
    private final ArrayBlockingQueue<String> commands=new ArrayBlockingQueue<>(96);
    private volatile boolean closing;
    private volatile Process child;
    private Screen screen;
    private TextView status;

    static boolean active() {return inUse.get();}

    @Override protected void onNewIntent(android.content.Intent intent) {
        super.onNewIntent(intent);
        if(screen==null || closing) return;
        Launch launch=Launch.from(intent);
        if(launch==Launch.WEB)startActivity(new android.content.Intent(this,WebActivity.class));
        else if(launch!=Launch.DESKTOP) send(launch.id);
        controls(false);
        screen.requestFocus();
    }

    private void dashboard() {
        controls(false);
        startActivity(new android.content.Intent(this,LinuxActivity.class)
            .addFlags(android.content.Intent.FLAG_ACTIVITY_NEW_TASK));
    }

    private Studio ui;
    private LinearLayout row;
    private HorizontalScrollView bar;
    private Button handle;

    private void send(String message) {
        if(!closing && message.indexOf('\n')<0 && message.indexOf('\r')<0 && message.length()<=2053) {
            if(screen!=null) screen.wake();
            if(!message.startsWith("move ") || commands.remainingCapacity()>12)
                commands.offer(message);
        }
    }

    private void action(String title, Runnable command) {
        ui.space(row,6);
        ui.button(row,title,false,command);
    }

    private void controls(boolean open) {
        bar.setVisibility(open?View.VISIBLE:View.GONE);
        handle.setVisibility(open?View.GONE:View.VISIBLE);
    }

    private void confirmClose() {
        new android.app.AlertDialog.Builder(this)
            .setTitle("¿Cerrar el escritorio?")
            .setMessage("Guarda tus documentos antes de cerrar. Se terminarán las aplicaciones abiertas.")
            .setNegativeButton("Volver",null)
            .setPositiveButton("Cerrar sesión",(d,w)->finish()).show();
    }

    @Override public void onBackPressed() {
        controls(bar.getVisibility()!=View.VISIBLE);
    }

    private void immersive() {
        getWindow().getDecorView().setSystemUiVisibility(
            View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION |
            View.SYSTEM_UI_FLAG_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_STABLE |
            View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN);
    }

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        if(!inUse.compareAndSet(false,true)) {finish();return;}
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        ui=new Studio(this);
        FrameLayout page=new FrameLayout(this);
        page.setBackgroundColor(Studio.NIGHT);
        screen=new Screen(this,this::send);
        page.addView(screen,-1,-1);
        LinearLayout splash=ui.group(true,24);
        splash.setGravity(Gravity.CENTER);
        splash.setBackground(ui.panel(Studio.CARD,22));
        boolean plasma=getSharedPreferences("display",0).getBoolean("plasma",false);
        ui.label(splash,plasma?"Iniciando KDE Plasma":"Iniciando XFCE",22,Studio.WHITE,true);
        ui.space(splash,12);
        ProgressBar progress=new ProgressBar(this,null,android.R.attr.progressBarStyleHorizontal);
        progress.setIndeterminate(true);
        splash.addView(progress,ui.dp(240),ui.dp(8));
        page.addView(splash,new FrameLayout.LayoutParams(-2,-2,Gravity.CENTER));
        screen.firstFrame=()->splash.setVisibility(View.GONE);
        handle=ui.button(null,"‹",false,()->controls(true));
        handle.setTextSize(24);
        handle.setPadding(0,0,0,0);
        handle.setTextColor(Studio.MINT);
        handle.setAlpha(.82f);
        handle.setContentDescription("Controles de Parrot");
        page.addView(handle,new FrameLayout.LayoutParams(ui.dp(29),ui.dp(60),Gravity.END|Gravity.CENTER_VERTICAL));
        bar=new HorizontalScrollView(this);
        bar.setBackground(ui.panel(Studio.NIGHT,22));
        row=ui.group(false,8);
        ui.button(row,"Ocultar",true,()->controls(false));
        ui.space(row,12);
        status=ui.label(row,"Parrot",15,Studio.MINT,true);
        ui.space(row,6);
        action("Inicio",this::dashboard);
        action("Teclado",()->{
            controls(false);
            screen.requestFocus();
            getSystemService(android.view.inputmethod.InputMethodManager.class).showSoftInput(screen,0);
        });
        if(new File(getFilesDir(),"parrot/usr/bin/wmctrl").isFile())
            action("Ajustar",()->{send("fit");controls(false);});
        action("Internet",()->{controls(false);browse(null);});
        action("Archivos",()->{send("files");controls(false);});
        action("Compartido",()->{send("shared");controls(false);});
        action("Editor",()->{send("editor");controls(false);});
        action("Terminal",()->{send("term");controls(false);});
        if(new File(getFilesDir(),"parrot/usr/bin/xfce4-appfinder").isFile())
            action("Aplicaciones",()->{send("apps");controls(false);});
        if(new File(getFilesDir(),"parrot/usr/bin/netsurf-gtk").isFile())
            action("NetSurf",()->{send("web");controls(false);});
        action("Intro",()->send("key Return"));
        action("Esc",()->send("key Escape"));
        action("Cambiar",()->send("key alt+Tab"));
        action("Cerrar escritorio",this::confirmClose);
        bar.addView(row);
        FrameLayout.LayoutParams params=new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL);
        params.bottomMargin=ui.dp(55);
        page.addView(bar,params);
        controls(false);
        setContentView(page);
        page.setOnApplyWindowInsetsListener((v,i)->{
            if(android.os.Build.VERSION.SDK_INT>=30) {
                int bottom=i.getInsets(WindowInsets.Type.ime()).bottom;
                v.setPadding(0,0,0,bottom);
            }
            return i;
        });
        immersive();
        new Thread(this::session,"prisma-desktop").start();
    }

    @Override protected void onResume() {
        super.onResume();
        if(screen!=null)screen.onResume();
        immersive();
    }

    @Override protected void onPause() {
        if(screen!=null)screen.onPause();
        super.onPause();
    }

    private String asset(String name) throws IOException {
        try(InputStream in=getAssets().open(name)) {
            ByteArrayOutputStream data=new ByteArrayOutputStream();
            byte[] block=new byte[4096];
            int n;
            while((n=in.read(block))>0)data.write(block,0,n);
            return data.toString("UTF-8");
        }
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        int code=event.getKeyCode();
        if(code==KeyEvent.KEYCODE_BACK || KeyEvent.isModifierKey(code) ||
           code==KeyEvent.KEYCODE_VOLUME_UP || code==KeyEvent.KEYCODE_VOLUME_DOWN)
            return super.dispatchKeyEvent(event);
        if(event.getAction()==KeyEvent.ACTION_UP)return true;
        if(event.getAction()!=KeyEvent.ACTION_DOWN)return super.dispatchKeyEvent(event);
        String name=null;
        switch(code) {
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_ENTER: name="Return";break;
            case KeyEvent.KEYCODE_FORWARD_DEL: name="Delete";break;
            case KeyEvent.KEYCODE_DEL: name="BackSpace";break;
            case KeyEvent.KEYCODE_TAB: name="Tab";break;
            case KeyEvent.KEYCODE_ESCAPE: name="Escape";break;
            case KeyEvent.KEYCODE_DPAD_UP: name="Up";break;
            case KeyEvent.KEYCODE_DPAD_DOWN: name="Down";break;
            case KeyEvent.KEYCODE_DPAD_LEFT: name="Left";break;
            case KeyEvent.KEYCODE_DPAD_RIGHT: name="Right";break;
            default:
                int value=event.getUnicodeChar();
                if((event.isCtrlPressed() || event.isAltPressed()) && code>=KeyEvent.KEYCODE_A && code<=KeyEvent.KEYCODE_Z)
                    name=Character.toString((char)('a'+code-KeyEvent.KEYCODE_A));
                else if(value>=32 && value<=0xffff) {send("text "+(char)value);return true;}
                else return super.dispatchKeyEvent(event);
        }
        send("key "+(event.isCtrlPressed()?"ctrl+":"")+(event.isAltPressed()?"alt+":"")+(event.isShiftPressed()?"shift+":"")+name);
        return true;
    }

    private String sessionError;

    private void recover() {
        if(closing || isFinishing() || isDestroyed())return;
        new android.app.AlertDialog.Builder(this)
            .setTitle("El escritorio se detuvo")
            .setMessage(sessionError+"\nPuedes abrir una sesión ligera. Los archivos guardados siguen en tu perfil.")
            .setPositiveButton("Abrir XFCE",(d,w)->{
                getSharedPreferences("display",0).edit()
                    .putBoolean("plasma",false).putBoolean("virgl",false).apply();
                setIntent(new android.content.Intent(this,DesktopActivity.class));
                recreate();
            })
            .setNegativeButton("Volver a Inicio",(d,w)->{dashboard();finish();})
            .setCancelable(false).show();
    }

    private void error(String text) {
        sessionError=text;
        runOnUiThread(()->{if(!closing){controls(true);status.setText(text);}});
    }

    private void browse(String url) {
        if(!closing && !isFinishing() && hasWindowFocus())
            startActivity(new android.content.Intent(this,WebActivity.class).putExtra("url",url));
    }

    private void session() {
        WebLink links=null;
        GuestNetwork network=null;
        GuestGraphics graphics=null;
        Thread writer=null;
        try {
            File root=new File(getFilesDir(),"parrot");
            File buffer=new File(root,"tmp/prisma-ui/Xvfb_screen0");
            if(!new File(root,"usr/bin/Xvfb").isFile()) throw new IOException("Instala XFCE y Xvfb");
            if(buffer.exists()&&!buffer.delete()) throw new IOException("Pantalla en uso");
            File directory=buffer.getParentFile();
            if(!directory.isDirectory()&&!directory.mkdirs())throw new IOException("No se pudo abrir la pantalla");
            links=new WebLink(directory,url->runOnUiThread(()->browse(url)));
            network=new GuestNetwork(this,root);
            network.update();
            android.content.SharedPreferences prefs=getSharedPreferences("display",0);
            java.nio.file.Files.deleteIfExists(new File(directory,"virgl.ready").toPath());
            graphics=new GuestGraphics(this,directory);
            boolean requested=prefs.getBoolean("virgl",false);
            boolean virgl=requested && graphics.start();
            String profile=prefs.getBoolean("plasma",false)?"plasma":"xfce";
            String script=asset("desktop.sh").replace("##BRIDGE##",asset("bridge.py"));
            Launch app=Launch.from(getIntent());
            String launch=app==Launch.WEB?"":app.id;
            Process p=Parrot.desktop(root,getApplicationInfo().nativeLibraryDir,"/bin/bash","-c",script,"desktop",launch,Integer.toString(screen.stride),
                Integer.toString(screen.rows),Integer.toString(screen.initialW),
                Integer.toString(screen.initialH),profile,virgl?"virgl":"software");
            child=p;
            writer=new Thread(()->{
                try(BufferedWriter out=new BufferedWriter(new OutputStreamWriter(p.getOutputStream(),StandardCharsets.UTF_8))) {
                    while(true) {
                        String message=commands.take();
                        out.write(message);out.newLine();out.flush();
                        if(message.equals("close")) break;
                    }
                }catch(InterruptedException e){Thread.currentThread().interrupt();}
                catch(IOException e){p.destroy();}
            },"prisma-events");
            writer.start();
            if(requested) {
                File enabled=new File(directory,"virgl.ready");
                for(int i=0;i<150 && !closing && virgl && p.isAlive() && !enabled.isFile();i++)
                    Thread.sleep(100);
                boolean accelerated=virgl && enabled.isFile();
                if(!accelerated)graphics.close();
                runOnUiThread(()->{
                    status.setText(accelerated?"Parrot · VirGL":"Parrot · Software");
                    if(!accelerated && !closing)
                        Toast.makeText(this,"VirGL no disponible. Se usará software.",Toast.LENGTH_LONG).show();
                });
            }
            screen.render(buffer,p);
            if(!closing) error("Se cerró la pantalla de Linux");
        } catch(IOException e) {error(e.getMessage());}
        catch(InterruptedException e) {Thread.currentThread().interrupt();}
        finally {
            if(links!=null)links.close();
            if(network!=null)network.close();
            if(graphics!=null)graphics.close();
            try {
                if(child!=null) {
                    if(closing && child.isAlive()) child.waitFor(4,TimeUnit.SECONDS);
                    if(child.isAlive()) child.destroy();
                    if(!child.waitFor(4,TimeUnit.SECONDS))child.destroyForcibly().waitFor();
                    child.getInputStream().close();
                    child.getErrorStream().close();
                }
                if(writer!=null) {writer.interrupt();writer.join();}
            } catch(IOException ignored) {}
            catch(InterruptedException e) {Thread.currentThread().interrupt();}
            finally {
                screen.close();
                inUse.set(false);
                runOnUiThread(LinuxActivity::desktopClosed);
                if(sessionError!=null)runOnUiThread(this::recover);
            }
        }
    }

    @Override protected void onDestroy() {
        closing=true;
        commands.clear();
        commands.offer("close");
        if(screen!=null)screen.close();
        super.onDestroy();
    }
}
