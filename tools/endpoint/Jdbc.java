import java.sql.*; import java.util.*;
/** The JDBC driver's metadata, prepared and binary values: java -cp postgresql.jar:. Jdbc <url> <user>, PGPASSWORD. */
public class Jdbc {
  interface F { Object go() throws Exception; }
  static void step(String n, F f){ long t=System.nanoTime(); String v; try { v=String.valueOf(f.go()); } catch(Exception e){ v="ERROR "+e.getMessage().split("\n")[0]; } System.out.printf("%-16s %6.2f s  %s%n", n, (System.nanoTime()-t)/1e9, v.length()>220? v.substring(0,220):v); }
  static Object rows(ResultSet r, int... c) throws Exception { List<Object> o=new ArrayList<>(); while(r.next()){ StringBuilder b=new StringBuilder(); for(int i:c) b.append(r.getString(i)).append(' '); o.add(b.toString().trim()); } return o.size()+" "+o.subList(0,Math.min(3,o.size())); }
  public static void main(String[] a) throws Exception {
    Properties p=new Properties(); p.put("user",a[1]); p.put("password",System.getenv("PGPASSWORD")); p.put("ApplicationName","DBeaver"); 
    Connection c=DriverManager.getConnection(a[0],p); DatabaseMetaData m=c.getMetaData(); String S="native_m4_public";
    step("product",()->m.getDatabaseProductName()+" "+m.getDatabaseProductVersion());
    step("schemas",()->rows(m.getSchemas(),1)); step("catalogs",()->rows(m.getCatalogs(),1));
    step("tables",()->rows(m.getTables(null,S,"%",new String[]{"TABLE","VIEW"}),2,3,4));
    step("columns",()->rows(m.getColumns(null,S,"film","%"),4,6,7,9));
    step("primary keys",()->rows(m.getPrimaryKeys(null,S,"film"),4)); step("imported keys",()->rows(m.getImportedKeys(null,S,"film"),4));
    step("indexes",()->rows(m.getIndexInfo(null,S,"film",false,false),6)); step("type info",()->rows(m.getTypeInfo(),1)); step("table types",()->rows(m.getTableTypes(),1));
    step("read only",()->{c.setReadOnly(true); return c.isReadOnly();});
    step("prepared",()->{PreparedStatement s=c.prepareStatement("SELECT film_id, title, rental_rate, last_update, special_features FROM "+S+".film WHERE film_id > ? AND rental_rate < ? AND title LIKE ? AND last_update > ? ORDER BY film_id"); s.setInt(1,5); s.setBigDecimal(2,new java.math.BigDecimal("3.5")); s.setString(3,"A%"); s.setTimestamp(4,Timestamp.valueOf("2001-01-01 00:00:00")); Object o=null; for(int i=0;i<7;i++) o=rows(s.executeQuery(),1,2,3,4,5); return o;});
    step("fetch size",()->{c.setAutoCommit(false); Statement s=c.createStatement(); s.setFetchSize(200); ResultSet r=s.executeQuery("SELECT * FROM "+S+".payment"); int n=0; while(r.next()) n++; c.commit(); c.setAutoCommit(true); return n;});
    step("binary types",()->{PreparedStatement s=c.prepareStatement("SELECT 1::int2, 2::int4, 3::int8, 1.5::float4, 2.5::float8, 12345.678::numeric(10,3), date '2024-01-31', timestamp '2024-01-31 10:20:30.5', timestamptz '2024-01-31 10:20:30+00', true, 'x'"); Object o=null; for(int i=0;i<7;i++) o=rows(s.executeQuery(),1,2,3,4,5,6,7,8,9,10,11); return o;});
    step("error+rollback",()->{c.setAutoCommit(false); try{c.createStatement().executeQuery("SELECT nope FROM "+S+".film");}catch(SQLException e){ String st=e.getSQLState(); try{c.createStatement().executeQuery("SELECT 1");}catch(SQLException f){ st+=" "+f.getSQLState(); } c.rollback(); ResultSet r=c.createStatement().executeQuery("SELECT 7"); r.next(); st+=" "+r.getInt(1); c.setAutoCommit(true); return st;} return "?";});
    step("write",()->c.createStatement().executeUpdate("DELETE FROM "+S+".film"));
    step("schema",()->{c.setSchema(S); ResultSet r=c.createStatement().executeQuery("SELECT count(*) FROM film"); r.next(); return c.getSchema()+" "+r.getInt(1);});
    c.close();
  }
}
