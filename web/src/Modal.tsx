import {useEffect,useId,useRef,type ReactNode} from 'react';

export type SettingsPanel='display'|'privacy'|'data'|'export'|'history'|'delete'|'caregivers';

export default function Modal({title,description,children,onClose,busy=false}:{title:string;description?:string;children:ReactNode;onClose:()=>void;busy?:boolean}){
 const ref=useRef<HTMLDialogElement>(null),titleId=useId(),descriptionId=useId();
 useEffect(()=>{const dialog=ref.current;if(dialog&&!dialog.open)dialog.showModal();return()=>{if(dialog?.open)dialog.close()}},[]);
 return <dialog ref={ref} className="settings-modal" aria-labelledby={titleId} aria-describedby={description?descriptionId:undefined} onCancel={e=>{e.preventDefault();if(!busy)onClose()}} onClick={e=>{if(busy||e.target!==e.currentTarget)return;const r=e.currentTarget.getBoundingClientRect();if(e.clientX<r.left||e.clientX>r.right||e.clientY<r.top||e.clientY>r.bottom)onClose()}}>
 <div className="modal-header"><div><h2 id={titleId}>{title}</h2>{description&&<p id={descriptionId}>{description}</p>}</div><button type="button" className="modal-close" aria-label="Close dialog" disabled={busy} onClick={onClose}>×</button></div>
 <div className="modal-body">{children}</div></dialog>;
}
