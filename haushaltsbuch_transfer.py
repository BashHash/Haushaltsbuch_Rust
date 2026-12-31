import argparse,csv,json,os,sqlite3,sys
from pathlib import Path
from datetime import datetime,date
from decimal import Decimal,ROUND_HALF_UP
F=['datum','kategorie','beschreibung','konto','betrag_cent','paypal','regelmaessig']
def database():return Path(os.environ.get('LOCALAPPDATA',str(Path.home()/'AppData/Local')))/'HaushaltsbuchRust'/'haushaltsbuch.db'
def read(path):
 if path.suffix.lower()=='.json':
  x=json.loads(path.read_text(encoding='utf-8-sig'));return x.get('bookings',x.get('buchungen',[])) if isinstance(x,dict) else x
 if path.suffix.lower()=='.csv':
  with path.open(encoding='utf-8-sig',newline='') as f:
   first=f.readline();f.seek(0);return list(csv.DictReader(f,delimiter=';' if ';' in first else ','))
 if path.suffix.lower()=='.xlsx':
  from openpyxl import load_workbook
  w=load_workbook(path,read_only=True,data_only=True);sh=w['Buchungen'] if 'Buchungen' in w.sheetnames else w.active
  it=sh.values;head=next(it);rows=[dict(zip(head,row)) for row in it if any(v is not None for v in row)];w.close();return rows
 raise ValueError('Nur CSV, JSON oder XLSX')
def normalize(row):
 keys={str(k).strip().lower():k for k in row}
 def get(*aliases,default=None):
  for a in aliases:
   if a in keys:return row[keys[a]],a
  return default,''
 d,_=get('datum','date','buchungsdatum');
 if isinstance(d,(date,datetime)):d=d.strftime('%Y-%m-%d')
 else:
  for fmt in ('%d.%m.%Y','%Y-%m-%d'):
   try:d=datetime.strptime(str(d).strip(),fmt).strftime('%Y-%m-%d');break
   except ValueError:pass
  else:raise ValueError('Datum ungueltig')
 cat,_=get('kategorie','category');desc,_=get('beschreibung','description','verwendungszweck');acc,_=get('konto','account')
 amount,field=get('betrag_cent','amount_cents','betrag','amount')
 if field in ('betrag_cent','amount_cents'):amount=int(amount)
 else:
  a=str(amount).replace('€','').replace(' ','').strip();a=a.replace('.','').replace(',','.') if ',' in a else a
  amount=int((Decimal(a)*100).quantize(Decimal('1'),rounding=ROUND_HALF_UP))
 def flag(v):return int(str(v).strip().lower() in ('1','true','ja','yes','wahr','x'))
 pay,_=get('paypal',default=0);reg,_=get('regelmaessig','regelmäßig','regular',default=0)
 if not cat or not acc:raise ValueError('Kategorie oder Konto fehlt')
 return (d,str(cat).strip(),str(desc or '').strip(),str(acc).strip(),amount,flag(pay),flag(reg))
def main():
 a=argparse.ArgumentParser();a.add_argument('action',choices=['import','export']);a.add_argument('file',type=Path);a.add_argument('--apply',action='store_true');a.add_argument('--db',type=Path,default=database());o=a.parse_args()
 try:
  if not o.db.is_file():raise ValueError('Datenbank fehlt')
  conn=sqlite3.connect(o.db)
  if not set(F).issubset({r[1] for r in conn.execute('PRAGMA table_info(bookings)')}):raise ValueError('Unerwartetes Buchungsschema')
  if o.action=='export':
   if o.file.exists():raise ValueError('Zieldatei existiert bereits')
   data=[dict(zip(F,row)) for row in conn.execute('SELECT '+','.join(F)+' FROM bookings ORDER BY datum,id')]
   if o.file.suffix.lower()=='.json':o.file.write_text(json.dumps({'bookings':data},ensure_ascii=False,indent=2),encoding='utf-8')
   elif o.file.suffix.lower()=='.csv':
    with o.file.open('w',encoding='utf-8-sig',newline='') as f:
     w=csv.DictWriter(f,fieldnames=F,delimiter=';');w.writeheader();w.writerows(data)
   elif o.file.suffix.lower()=='.xlsx':
    from openpyxl import Workbook
    from openpyxl.styles import Font,PatternFill
    w=Workbook();s=w.active;s.title='Buchungen';s.append(F)
    for c in s[1]:c.font=Font(bold=True,color='FFFFFF');c.fill=PatternFill('solid',fgColor='17365C')
    for row in data:s.append([("'"+str(row[k])) if isinstance(row[k],str) and row[k].startswith(('=','+','-','@')) else row[k] for k in F])
    s.freeze_panes='A2';s.auto_filter.ref=s.dimensions
    for col,width in {'A':17,'B':22,'C':48,'D':24,'E':18,'F':12,'G':18}.items():s.column_dimensions[col].width=width
    w.save(o.file)
   else:raise ValueError('Nur CSV, JSON oder XLSX')
   print(len(data),'Buchungen exportiert')
  else:
   parsed=[];errors=[]
   for n,row in enumerate(read(o.file),2):
    try:parsed.append(normalize(row))
    except Exception as e:errors.append(f'Zeile {n}: {e}')
   existing=set(conn.execute('SELECT '+','.join(F)+' FROM bookings'))
   new=[];seen=set(existing);duplicates=0
   for row in parsed:
    if row in seen:duplicates+=1
    else:new.append(row);seen.add(row)
   print(f'Vorschau: {len(new)} neue Buchungen, {duplicates} Dubletten, {len(errors)} Fehler')
   if errors:raise ValueError('; '.join(errors[:5]))
   accounts={x[0] for x in conn.execute('SELECT name FROM accounts')}
   unknown={x[3] for x in new}-accounts
   if unknown:raise ValueError('Unbekannte Konten: '+', '.join(sorted(unknown)))
   if o.apply:
    backup=o.db.with_name(o.db.stem+'_backup_'+datetime.now().strftime('%Y%m%d_%H%M%S_%f')+'.db')
    with sqlite3.connect(backup) as dest:conn.backup(dest)
    with conn:conn.executemany('INSERT INTO bookings('+','.join(F)+') VALUES(?,?,?,?,?,?,?)',new)
    print(f'{len(new)} importiert. Sicherung: {backup}')
   else:print('Keine Daten geaendert')
  conn.close()
 except Exception as e:print('FEHLER:',e,file=sys.stderr);sys.exit(1)
if __name__=='__main__':main()
