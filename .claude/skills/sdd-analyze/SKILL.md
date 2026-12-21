---
name: sdd-analyze
description: "Analizar la coherencia de spec, plan y tareas (speckit-analyze con opus)"
argument-hint: "Enfoque del análisis (opcional)"
model: opus
context: fork
background: false
disable-model-invocation: true
---

Lee `.claude/skills/speckit-analyze/SKILL.md` y sigue sus instrucciones completas, como si
se hubiera invocado `/speckit-analyze`. No la invoques con la herramienta Skill.

Donde ese fichero diga `$ARGUMENTS`, usa esta entrada del usuario (puede estar vacía):

```text
$ARGUMENTS
```
