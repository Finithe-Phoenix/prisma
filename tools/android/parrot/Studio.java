package dev.prismaemu.linux;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.*;
import android.view.*;
import android.widget.*;

final class Studio {
    static final int NIGHT=0xff080f1c, CARD=0xff101d2d, LINE=0xff223448,
        WHITE=0xffeef6ff, MUTED=0xff9db4ca, MINT=0xff64efcf;
    private final Context context;
    Studio(Context context) {this.context=context;}

    int dp(int n) {return Math.round(n*context.getResources().getDisplayMetrics().density);}

    GradientDrawable panel(int color,int radius) {
        GradientDrawable bg=new GradientDrawable();
        bg.setColor(color);
        bg.setCornerRadius(dp(radius));
        return bg;
    }

    LinearLayout group(boolean column,int pad) {
        LinearLayout row=new LinearLayout(context);
        row.setOrientation(column?LinearLayout.VERTICAL:LinearLayout.HORIZONTAL);
        row.setGravity(column?Gravity.START:Gravity.CENTER_VERTICAL);
        row.setPadding(dp(pad),dp(pad),dp(pad),dp(pad));
        return row;
    }

    TextView label(LinearLayout parent,String text,int size,int color,boolean bold) {
        TextView v=new TextView(context);
        v.setText(text);
        v.setTextColor(color);
        v.setTextSize(size);
        if(bold) v.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        parent.addView(v);
        return v;
    }

    void space(LinearLayout parent,int size) {
        parent.addView(new Space(context),dp(size),dp(size));
    }

    void stretch(View v) {
        LinearLayout.LayoutParams p=(LinearLayout.LayoutParams)v.getLayoutParams();
        p.width=0;
        p.weight=1;
        v.setLayoutParams(p);
    }

    Button button(LinearLayout row,String text,boolean primary,Runnable action) {
        Button b=new Button(context);
        b.setAllCaps(false);
        b.setText(text);
        b.setTextSize(14);
        b.setMinWidth(0);
        b.setMinimumWidth(0);
        b.setPadding(dp(15),0,dp(15),0);
        b.setTextColor(primary?NIGHT:WHITE);
        b.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        b.setStateListAnimator(null);
        b.setBackground(new RippleDrawable(ColorStateList.valueOf(0x478babc2),
            panel(primary?MINT:0xff1c3045,13),null));
        b.setOnClickListener(v->action.run());
        if(row!=null) row.addView(b,new LinearLayout.LayoutParams(-2,dp(48)));
        return b;
    }

    // Original folded bird and ridgeline, drawn at the card's actual resolution.
    static final class Sky extends View {
        private final Paint ink=new Paint(Paint.ANTI_ALIAS_FLAG);
        Sky(Context context){super(context);}
        private void facet(Canvas c,int color,float... xy) {
            Path p=new Path();
            p.moveTo(xy[0],xy[1]);
            for(int i=2;i<xy.length;i+=2) p.lineTo(xy[i],xy[i+1]);
            p.close();
            ink.setColor(color);
            c.drawPath(p,ink);
        }
        @Override protected void onDraw(Canvas c) {
            float w=getWidth(),h=getHeight();
            ink.setShader(new LinearGradient(0,0,w,h,0xff1b3762,0xff086965,Shader.TileMode.CLAMP));
            c.drawRect(0,0,w,h,ink);
            ink.setShader(null);
            for(int i=1;i<65;i++) {
                ink.setColor(0x77d9fff5);
                c.drawCircle((i*73%101)*w/100,(i*i*17%97)*h/130,w/660,ink);
            }
            c.save();
            c.scale(w/400,h/240);
            facet(c,0xff206983,0,195,95,133,191,189,318,115,400,165,400,240,0,240);
            facet(c,0xff124566,0,168,59,155,180,212,344,141,400,164,400,240,0,240);
            facet(c,0xff10293e,0,192,56,176,202,229,344,186,400,151,400,240,0,240);
            c.restore();
            c.translate(w/2,h*.46f);
            float s=Math.min(w/325,h/215);
            c.scale(s,s);
            ink.setColor(0x1b89f5e1);
            c.drawCircle(0,0,97,ink);
            facet(c,0xff45b0f2,-116,94,-12,1,12,21);
            facet(c,0xff3371ce,-116,94,9,9,-19,47);
            facet(c,0xff48e9df,-12,1,-59,-85,30,-15,12,21);
            facet(c,0xff8efbe7,-59,-85,20,-42,30,-15);
            facet(c,0xff2e9acd,-12,1,-92,-46,-19,47);
            facet(c,0xff56e5cf,-19,47,25,-42,72,-36,39,23);
            facet(c,0xffb5fff1,25,-42,53,-57,79,-37,54,-20);
            facet(c,0xff0c3447,79,-37,91,-17,82,0,73,-16,54,-20);
            ink.setColor(NIGHT);
            c.drawCircle(55,-39,4,ink);
        }
    }
}
