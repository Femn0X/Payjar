// JDK 17+ source-launcher worker. No third-party dependencies.
import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

class PayjarJavaBridge {
    final Path root;
    final URLClassLoader loader;
    final Map<Long,Object> objects = new HashMap<>();
    final IdentityHashMap<Object,Long> identities = new IdentityHashMap<>();
    final Map<Long,Integer> leases = new HashMap<>();
    final Map<String,Class<?>> modules = new HashMap<>();
    long serial = 0;

    PayjarJavaBridge(Path root) throws Exception {
        this.root = root.toRealPath();
        loader = new URLClassLoader(new URL[]{this.root.toUri().toURL()}, ClassLoader.getPlatformClassLoader());
    }
    static Map<String,Object> map(Object... pairs) {
        Map<String,Object> result = new LinkedHashMap<>();
        for (int i=0;i<pairs.length;i+=2) result.put((String)pairs[i],pairs[i+1]);
        return result;
    }
    Object encode(Object v) {
        if (v == null || v instanceof String || v instanceof Boolean) return v;
        if (v instanceof Character) return v.toString();
        if (v instanceof Byte || v instanceof Short || v instanceof Integer || v instanceof Long)
            return map("int", v.toString());
        if (v instanceof Float || v instanceof Double) {
            double d = ((Number)v).doubleValue();
            if (!Double.isFinite(d)) throw new IllegalArgumentException("non-finite number");
            return d;
        }
        Long id = identities.get(v);
        if (id == null) {
            id = ++serial;
            identities.put(v,id); objects.put(id,v); leases.put(id,0);
        }
        leases.put(id,leases.get(id)+1);
        return map("ref",id);
    }
    Object object(Object id) {
        Object v = objects.get(((Number)id).longValue());
        if (v == null) throw new IllegalArgumentException("invalid remote handle");
        return v;
    }
    Object decode(Object v) {
        if (v instanceof List<?> list) {
            List<Object> out = new ArrayList<>();
            for (Object x:list) out.add(decode(x));
            return out;
        }
        if (v instanceof Map<?,?> m) {
            if (m.containsKey("ref")) return object(m.get("ref"));
            if (m.containsKey("int")) return Long.valueOf((String)m.get("int"));
            if (m.get("map") instanceof Map<?,?> values) {
                Map<String,Object> out = new LinkedHashMap<>();
                for (var e:values.entrySet()) out.put((String)e.getKey(),decode(e.getValue()));
                return out;
            }
            throw new IllegalArgumentException("invalid bridge value");
        }
        return v;
    }
    static Class<?> box(Class<?> t) {
        if (!t.isPrimitive()) return t;
        if (t==int.class) return Integer.class;
        if (t==long.class) return Long.class;
        if (t==short.class) return Short.class;
        if (t==byte.class) return Byte.class;
        if (t==double.class) return Double.class;
        if (t==float.class) return Float.class;
        if (t==boolean.class) return Boolean.class;
        if (t==char.class) return Character.class;
        return Void.class;
    }
    record Conversion(Object value,int cost) {}
    static Conversion convert(Object value,Class<?> target) {
        Class<?> t = box(target);
        if (value==null) return target.isPrimitive()?null:new Conversion(null,4);
        if (t==value.getClass()) return new Conversion(value,0);
        if (t==Object.class) return new Conversion(value,6);
        if (t.isInstance(value)) return new Conversion(value,1);
        if (value instanceof Long n) {
            if (t==Integer.class && n>=Integer.MIN_VALUE && n<=Integer.MAX_VALUE) return new Conversion(n.intValue(),2);
            if (t==Short.class && n>=Short.MIN_VALUE && n<=Short.MAX_VALUE) return new Conversion(n.shortValue(),3);
            if (t==Byte.class && n>=Byte.MIN_VALUE && n<=Byte.MAX_VALUE) return new Conversion(n.byteValue(),4);
        }
        if (value instanceof Number n) {
            if (t==Double.class) return new Conversion(n.doubleValue(),3);
            if (t==Float.class && Float.isFinite(n.floatValue())) return new Conversion(n.floatValue(),4);
        }
        if (t==Character.class && value instanceof String s && s.length()==1) return new Conversion(s.charAt(0),2);
        if (target.isArray() && value instanceof List<?> list) {
            Object arr = Array.newInstance(target.getComponentType(),list.size());
            for(int i=0;i<list.size();i++) {
                Conversion c = convert(list.get(i),target.getComponentType());
                if(c==null) return null;
                Array.set(arr,i,c.value());
            }
            return new Conversion(arr,3);
        }
        return null;
    }
    static Object converted(Object value,Class<?> t) {
        Conversion c=convert(value,t);
        if(c==null) throw new IllegalArgumentException("cannot convert argument to "+t.getTypeName());
        return c.value();
    }
    record Match(Executable executable,Object[] args,int cost) {}
    static Match choose(List<? extends Executable> options,List<?> values) {
        Match best=null; boolean tie=false;
        for(Executable e:options) {
            if(e.isVarArgs() || e.getParameterCount()!=values.size()) continue;
            Class<?>[] params=e.getParameterTypes();
            Object[] args=new Object[params.length]; int cost=0; boolean valid=true;
            for(int i=0;i<params.length;i++){
                Conversion c=convert(values.get(i),params[i]);
                if(c==null){valid=false;break;}
                args[i]=c.value(); cost+=c.cost();
            }
            if(!valid) continue;
            if(best==null || cost<best.cost()){best=new Match(e,args,cost);tie=false;}
            else if(cost==best.cost()) tie=true;
        }
        if(best==null) throw new IllegalArgumentException("no compatible public overload");
        if(tie) throw new IllegalArgumentException("ambiguous public overload");
        return best;
    }
    record MethodHandle(Object receiver,String name) {}
    static Class<?> type(Object o){return o instanceof Class<?> c?c:o.getClass();}
    static boolean visible(Member m,Object o){return Modifier.isStatic(m.getModifiers())==(o instanceof Class<?>);}
    static List<Method> methods(Object o,String name){
        List<Method> out=new ArrayList<>();
        for(Method m:type(o).getMethods())
            if(m.getName().equals(name) && visible(m,o) && !m.isBridge() && !m.isSynthetic()) out.add(m);
        return out;
    }
    static Object invoke(Object o,String name,List<?> args) throws Exception {
        Match m=choose(methods(o,name),args);
        return ((Method)m.executable()).invoke(o instanceof Class<?>?null:o,m.args());
    }
    static Object call(Object o,List<?> args) throws Exception {
        if(o instanceof Class<?> c){
            Match m=choose(Arrays.asList(c.getConstructors()),args);
            return ((Constructor<?>)m.executable()).newInstance(m.args());
        }
        if(o instanceof MethodHandle h) return invoke(h.receiver(),h.name(),args);
        throw new IllegalArgumentException("object is not callable");
    }
    static int index(Object x){return Math.toIntExact(((Number)x).longValue());}
    @SuppressWarnings({"unchecked","rawtypes"})
    Object execute(Map<?,?> q) throws Exception {
        String op=(String)q.get("op");
        if(op.equals("import")){
            String name=(String)q.get("module");
            if(!name.matches("[A-Za-z_$][A-Za-z0-9_$]*(\\.[A-Za-z_$][A-Za-z0-9_$]*)*"))
                throw new IllegalArgumentException("invalid Java class name");
            Path file=root.resolve(name.replace('.','/')+".class").toRealPath();
            if(!file.startsWith(root) || !Files.isRegularFile(file)) throw new IllegalArgumentException("class escapes runtime root");
            Class<?> c=modules.get(name);
            if(c==null){
                c=Class.forName(name,true,loader);
                if(c.getClassLoader()!=loader) throw new IllegalArgumentException("expected project-local class");
                modules.put(name,c);
            }
            return encode(c);
        }
        if(op.equals("release")){
            for(Object key:(List<?>)q.get("objects")){
                long id=((Number)key).longValue();
                Integer n=leases.get(id);
                if(n==null) throw new IllegalArgumentException("invalid handle release");
                if(n==1){identities.remove(objects.remove(id));leases.remove(id);}
                else leases.put(id,n-1);
            }
            return null;
        }
        Object o=object(q.get("object"));
        String name=(String)q.get("name");
        switch(op){
            case "get":
                try{
                    Field f=type(o).getField(name);
                    if(!visible(f,o)) throw new NoSuchFieldException(name);
                    return encode(f.get(o instanceof Class<?>?null:o));
                }catch(NoSuchFieldException e){
                    if(methods(o,name).isEmpty()) throw e;
                    return encode(new MethodHandle(o,name));
                }
            case "set":{
                Field f=type(o).getField(name);
                if(!visible(f,o)) throw new NoSuchFieldException(name);
                f.set(o instanceof Class<?>?null:o,converted(decode(q.get("value")),f.getType()));
                return null;
            }
            case "call": return encode(call(o,(List<?>)decode(q.get("args"))));
            case "member_call": return encode(invoke(o,name,(List<?>)decode(q.get("args"))));
            case "index":{
                Object k=decode(q.get("key"));
                if(o.getClass().isArray()) return encode(Array.get(o,index(k)));
                if(o instanceof List<?> l) return encode(l.get(index(k)));
                if(o instanceof Map<?,?> m) return encode(m.get(k));
                throw new IllegalArgumentException("object is not indexable");
            }
            case "index_set":{
                Object k=decode(q.get("key")),v=decode(q.get("value"));
                if(o.getClass().isArray()) Array.set(o,index(k),converted(v,o.getClass().getComponentType()));
                else if(o instanceof List l) l.set(index(k),v);
                else if(o instanceof Map m) m.put(k,v);
                else throw new IllegalArgumentException("object is not indexable");
                return null;
            }
            case "len":
                if(o.getClass().isArray()) return encode(Array.getLength(o));
                if(o instanceof Collection<?> c) return encode(c.size());
                if(o instanceof Map<?,?> m) return encode(m.size());
                throw new IllegalArgumentException("object has no length");
            case "iter":
                if(o instanceof Iterable<?> i) return encode(i.iterator());
                if(o instanceof Map<?,?> m) return encode(m.keySet().iterator());
                if(o.getClass().isArray()) return encode(new Iterator<Object>(){
                    int i=0;
                    public boolean hasNext(){return i<Array.getLength(o);}
                    public Object next(){if(!hasNext())throw new NoSuchElementException();return Array.get(o,i++);}
                });
                throw new IllegalArgumentException("object is not iterable");
            case "next":
                if(o instanceof Iterator<?> i) return i.hasNext()?map("done",false,"value",encode(i.next())):map("done",true);
                throw new IllegalArgumentException("not an iterator");
            case "display": return String.valueOf(o);
            default: throw new IllegalArgumentException("unknown bridge operation");
        }
    }

    // Small JSON codec for the existing newline-delimited protocol. All
    // integer tokens remain Long, never silently rounded through double.
    static final class Json {
        final String s; int i=0;
        Json(String s){this.s=s;}
        void ws(){while(i<s.length() && Character.isWhitespace(s.charAt(i)))i++;}
        char ch(){return i<s.length()?s.charAt(i):'\0';}
        boolean eat(char c){ws();if(ch()==c){i++;return true;}return false;}
        void need(char c){if(!eat(c))throw new IllegalArgumentException("expected "+c);}
        Object parse(){Object v=value(0);ws();if(i!=s.length())throw new IllegalArgumentException("trailing JSON");return v;}
        Object value(int depth){
            if(depth>128)throw new IllegalArgumentException("JSON nesting limit");
            ws(); char c=ch();
            if(c=='"')return string();
            if(c=='{'){
                i++;Map<String,Object> m=new LinkedHashMap<>();
                if(eat('}'))return m;
                do{ws();String key=string();need(':');m.put(key,value(depth+1));}while(eat(','));
                need('}');return m;
            }
            if(c=='['){
                i++;List<Object> a=new ArrayList<>();
                if(eat(']'))return a;
                do{a.add(value(depth+1));}while(eat(','));
                need(']');return a;
            }
            if(s.startsWith("true",i)){i+=4;return true;}
            if(s.startsWith("false",i)){i+=5;return false;}
            if(s.startsWith("null",i)){i+=4;return null;}
            int start=i;
            while(i<s.length() && "-+0123456789.eE".indexOf(ch())>=0)i++;
            String n=s.substring(start,i);
            if(!n.matches("-?(0|[1-9][0-9]*)(\\.[0-9]+)?([eE][+-]?[0-9]+)?"))throw new IllegalArgumentException("invalid JSON value");
            if(n.indexOf('.')>=0 || n.indexOf('e')>=0 || n.indexOf('E')>=0){
                double d=Double.parseDouble(n);if(!Double.isFinite(d))throw new IllegalArgumentException("non-finite JSON number");return d;
            }
            return Long.parseLong(n);
        }
        String string(){
            need('"');StringBuilder out=new StringBuilder();
            while(i<s.length()){
                char c=s.charAt(i++);
                if(c=='"')return out.toString();
                if(c<32)throw new IllegalArgumentException("invalid JSON string");
                if(c!='\\'){out.append(c);continue;}
                if(i==s.length())break;
                c=s.charAt(i++);
                switch(c){
                    case '"','\\','/' -> out.append(c);
                    case 'b' -> out.append('\b'); case 'f' -> out.append('\f');
                    case 'n' -> out.append('\n'); case 'r' -> out.append('\r'); case 't' -> out.append('\t');
                    case 'u' -> {if(i+4>s.length())throw new IllegalArgumentException("invalid unicode");out.append((char)Integer.parseInt(s.substring(i,i+4),16));i+=4;}
                    default -> throw new IllegalArgumentException("invalid JSON escape");
                }
            }
            throw new IllegalArgumentException("unterminated JSON string");
        }
        static String write(Object v){
            if(v==null)return "null";
            if(v instanceof Boolean || v instanceof Number)return v.toString();
            if(v instanceof String s){
                StringBuilder out=new StringBuilder("\"");
                for(int i=0;i<s.length();i++){
                    char c=s.charAt(i);
                    if(c=='"' || c=='\\')out.append('\\').append(c);
                    else if(c<32 || c>126)out.append(String.format("\\u%04x",(int)c));
                    else out.append(c);
                }
                return out.append('"').toString();
            }
            if(v instanceof Map<?,?> m){
                StringJoiner j=new StringJoiner(",","{","}");
                for(var e:m.entrySet())j.add(write(e.getKey())+":"+write(e.getValue()));
                return j.toString();
            }
            if(v instanceof List<?> a){
                StringJoiner j=new StringJoiner(",","[","]");for(Object x:a)j.add(write(x));return j.toString();
            }
            throw new IllegalArgumentException("invalid JSON output");
        }
    }
    public static void main(String[] args) throws Exception {
        PrintStream wire=System.out;
        System.setOut(System.err);
        PayjarJavaBridge bridge=new PayjarJavaBridge(Path.of(args[0]));
        try(BufferedReader in=new BufferedReader(new InputStreamReader(System.in,StandardCharsets.UTF_8)); URLClassLoader loader=bridge.loader){
            for(String line;(line=in.readLine())!=null;){
                Object id=null;Map<String,Object> reply;
                try{
                    Map<?,?> q=(Map<?,?>)new Json(line).parse();id=q.get("id");
                    if("shutdown".equals(q.get("op")))break;
                    reply=map("id",id,"result",bridge.execute(q));
                }catch(Exception | LinkageError e){
                    Throwable cause=e instanceof InvocationTargetException && e.getCause()!=null?e.getCause():e;
                    reply=map("id",id,"error",cause.toString());
                }
                wire.println("PJBRIDGE "+Json.write(reply));wire.flush();
            }
        }
    }
}
