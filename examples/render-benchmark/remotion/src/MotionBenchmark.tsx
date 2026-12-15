import React from "react";
import {AbsoluteFill, Audio, Easing, Img, interpolate, staticFile, useCurrentFrame, useVideoConfig} from "remotion";

const ease = Easing.bezier(0.25, 0.1, 0.25, 1);
const Grid = () => <svg width="100%" height="100%" viewBox="0 0 1920 1080" style={{position:"absolute",inset:0}}>{Array.from({length:17},(_,i)=><path key={i} d={`M${i*120} 0v1080`} stroke="#22364a" strokeWidth="1" />)}</svg>;
const Shape = ({frame, fps}: {frame:number; fps:number}) => {
 const t=frame/fps;
 const nodeX=interpolate(t,[0,7,14,21,28],[1160,1700,1160,1700,1160],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const nodeY=interpolate(t,[0,3.5,7,10.5,14,17.5,21,24.5,28],[540,300,540,770,540,300,540,770,540],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const titleY=interpolate(t,[0,1.3],[395,355],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const titleO=interpolate(t,[0,1.3],[0,1],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const brandO=interpolate(t,[0,1.5,2.5],[0,0,1],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const tagO=interpolate(t,[0,2,3],[0,0,1],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 const zoom=interpolate(t,[0,28],[1,1.12],{extrapolateLeft:"clamp",extrapolateRight:"clamp"});
 const progress=interpolate(t,[0,28],[1,198],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 return <AbsoluteFill style={{fontFamily:"Arial, sans-serif",color:"#f2f5ff",overflow:"hidden",backgroundColor:"#080d19"}}>
   <Img src={staticFile("abstract_still.png")} style={{position:"absolute",width:"100%",height:"100%",objectFit:"cover",opacity:.7,transform:`scale(${zoom})`}} />
   <Grid />
   <div style={{position:"absolute",left:145,top:138,color:"#58e3ce",fontSize:24,fontWeight:700,letterSpacing:1}}>FIELD NOTES  /  VISUAL STUDY</div>
   <div style={{position:"absolute",left:150,top:titleY,opacity:titleO,fontSize:76,fontWeight:700}}>A calm path forward.</div>
   <div style={{position:"absolute",left:155,top:440,color:"#b7c6d9",fontSize:30}}>One still image. A little motion. A clear idea.</div>
   <svg width="100%" height="100%" viewBox="0 0 1920 1080" style={{position:"absolute",inset:0}}>
     <path d="M1120 525 C1240 280 1610 265 1740 500 C1850 710 1510 830 1200 650Z" fill="none" stroke="#32d8c4" strokeWidth="5"/>
     <path d="M1180 510 C1370 325 1650 350 1715 565 C1760 710 1450 775 1245 615Z" fill="none" stroke="#627cff" strokeWidth="3"/>
     <circle cx={nodeX} cy={nodeY+Math.sin(t*3)*10} r="13" fill="#e9fffa"/>
   </svg>
   <div style={{position:"absolute",left:1190,top:472,opacity:brandO,fontSize:86,fontWeight:700}}>RAVEN</div>
   <div style={{position:"absolute",left:1200,top:582,opacity:tagO,color:"#58e3ce",fontSize:21,letterSpacing:2}}>ANIMATE  /  PREVIEW  /  SHIP</div>
   <svg width="100%" height="100%" viewBox="0 0 1920 1080" style={{position:"absolute",inset:0}}><defs><filter id="soft"><feGaussianBlur stdDeviation="38"/></filter></defs><circle cx="1510" cy="515" r="120" fill="#35dcca" opacity=".13" filter="url(#soft)"/></svg>
   <div style={{position:"absolute",left:150,top:850,width:1590,height:7,background:"#253148"}}/><div style={{position:"absolute",left:150,top:850,width:progress,height:7,background:"#48e0ca"}}/>
   <div style={{position:"absolute",left:150,top:930,color:"#c4cde0",fontSize:23}}>KEYFRAMES   ·   CAMERA   ·   WGSL   ·   AUDIO</div>
 </AbsoluteFill>;
};

export const MotionBenchmark = () => {
 const frame=useCurrentFrame(); const {fps,durationInFrames}=useVideoConfig(); const t=frame/fps;
 const fade=interpolate(t,[27.4,28,28.6,30],[0,1,0,0],{extrapolateLeft:"clamp",extrapolateRight:"clamp"});
 const end=interpolate(t,[28,28.8,30],[0,1,1],{extrapolateLeft:"clamp",extrapolateRight:"clamp",easing:ease});
 return <AbsoluteFill><Shape frame={frame} fps={fps}/><Audio src={staticFile("ambient.wav")} volume={0.8}/>
  <AbsoluteFill style={{opacity:fade,backgroundColor:"#080d19"}} />
  <AbsoluteFill style={{opacity:end,display:"flex",alignItems:"center",justifyContent:"center",backgroundColor:"#080d19"}}>
   <div style={{width:920,height:330,background:"#111c2d",borderLeft:"7px solid #45e6cf",boxSizing:"border-box",padding:"115px 70px",position:"relative"}}>
    <div style={{fontSize:48,fontWeight:700}}>Make every frame count.</div><div style={{fontSize:23,color:"#a9b5cb",marginTop:25}}>Motion study  /  30 seconds  /  1080p</div>
   </div>
  </AbsoluteFill>
 </AbsoluteFill>;
};
