import { useEffect, useRef, useState } from 'react'
import { createPortal } from 'react-dom'
import { Check, RotateCcw, SlidersHorizontal, X } from 'lucide-react'
import { request } from './api.js'
import { cityEvents } from './city-events.js'
import './room-rules.css'

export default function RoomRules({ code }) {
  const [open,setOpen]=useState(false)
  return <>
    <button className="button secondary" type="button" onClick={e=>{
      e.currentTarget.closest('details').open=false
      setOpen(true)
    }}><SlidersHorizontal/>房间规则</button>
    {open && createPortal(<Editor code={code} close={()=>setOpen(false)}/>,document.body)}
  </>
}

function Editor({code,close}) {
  const ref=useRef(null)
  const [rules,setRules]=useState(null)
  const [tab,setTab]=useState('增伤')
  const [query,setQuery]=useState('')
  const [busy,setBusy]=useState(false)
  const [message,setMessage]=useState('')
  const [error,setError]=useState('')
  useEffect(()=>{
    const dialog=ref.current
    dialog.showModal()
    const abort=new AbortController()
    request('/rooms/rules?roomCode='+encodeURIComponent(code),undefined,abort.signal)
      .then(setRules).catch(err=>{if(!abort.signal.aborted)setError(err.message)})
    return ()=>{ abort.abort(); dialog.close() }
  },[code])
  const cities=rules?.cities ?? []
  const cards=rules?.cards ?? []
  const city=tab==='城邦'
  const total=cities.reduce((sum,c)=>sum+(c.enabled && c.id!=='rebellion'?Number(c.probability):0),0)
  const label=item=>item.name || cityEvents[item.id]?.name || item.id
  const rows=(city?cities:cards.filter(c=>c.category===tab)).filter(c=>label(c).toLowerCase().includes(query.trim().toLowerCase()))
  function update(next) {setMessage('');setError('');setRules(next)}
  function change(row,patch){
    const key=city?'cities':'cards'
    update({...rules,[key]:rules[key].map(c=>c.id===row.id?{...row,...patch}:c)})
  }
  function reset(){
    update({cards:cards.map(c=>({...c,enabled:true})),cities:cities.map(c=>({...c,enabled:true,probability:c.base}))})
  }
  async function save(){
    setBusy(true)
    setError('')
    try {
      const values={}
      for(const c of cities) {
        const probability=c.id==='rebellion'|| c.base===Number(c.probability)?null:Number(c.probability)
        if(!c.enabled || probability!==null)values[c.id]={enabled:c.enabled,probability}
      }
      await request('/rooms/rules',{roomCode:code,cities:values,blocked:cards.filter(c=>!c.enabled).map(c=>c.id)})
      setMessage('已保存，下次发牌生效')
    } catch(err){setError(err.message)}
    finally {setBusy(false)}
  }
  return <dialog className="rule-editor" ref={ref} onCancel={close} aria-labelledby="rule-heading">
    <header><h2 id="rule-heading">房间规则</h2><span>{code}</span>
      <button className="button icon-button quiet" onClick={close} aria-label="关闭"><X/></button>
    </header>
    {rules && <>
      <nav>{['增伤','趣味','城邦'].map(name=><button key={name} className={'button '+(name===tab?'primary':'quiet')} onClick={()=>{setTab(name);setQuery('')}}>{name}</button>)}
      <input type="search" placeholder={'搜索'+tab} aria-label="搜索规则" value={query} onChange={e=>setQuery(e.target.value)}/></nav>
      <p>{city?'触发概率合计 '+total+'% · 未触发 '+Math.max(0,100-total)+'%':'本房已启用 '+cards.filter(c=>c.enabled).length+' / '+cards.length+' 张'}</p>
      <fieldset disabled={busy} key={tab}>
        {rows.length===0 && <p>没有匹配的规则</p>}
        {rows.map(c=><div className="rule-line" key={c.id}>
          <label><input type="checkbox" checked={c.enabled} onChange={()=>change(c,{enabled:!c.enabled})}/>{label(c)}</label>
          {city && (c.id==='rebellion'?<small>剧情联动</small>:<>
            <input aria-label={label(c)+'触发概率'} type="number" disabled={!c.enabled} required min="0" max="100"
              value={c.probability} onChange={e=>change(c,{probability:e.target.value})}/>%
          </>)}
        </div>)}
      </fieldset>
      <footer><button className="button quiet" disabled={busy} onClick={reset}><RotateCcw/>恢复默认</button>
        <button className="button primary" onClick={save} disabled={busy || total>100 || cities.some(c=>c.probability==='' || !Number.isInteger(+c.probability) || +c.probability<0 || +c.probability>100)}><Check/>保存设置</button>
      </footer>
    </>}
    <p role="status" className={error||total>100?'error':''}>{error || (total>100?'概率合计不能超过 100%':message || (rules?'仅对当前房间生效，下次发牌应用。':'正在读取规则…'))}</p>
  </dialog>
}
